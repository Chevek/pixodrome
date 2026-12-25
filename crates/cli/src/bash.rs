//! Finds what is what in a bash script, only to show it: a mistake here styles a
//! word wrongly, and never changes the text.

/// What a character belongs to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Token {
    Plain,
    /// The name of a command, not the words of the language as `if`.
    Command,
    /// It starts with `-`.
    Option,
    /// It is in quotes, or is the text given to a command with `<<`.
    Quoted,
    Comment,
}

/// The token of each character of the script.
pub fn tokens(script: &str) -> Vec<Token> {
    let mut reader = Reader {
        script: script.chars().collect(),
        tokens: Vec::new(),
        here: Vec::new(),
    };
    reader.commands(Until::End);
    reader.tokens
}

/// What ends a series of commands or words.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Until {
    End,
    /// The parenthesis that closes a subshell.
    Closed,
    /// The same, for a list of words: `names=(one two)`.
    ListClosed,
}

/// The characters read have their token, the others not yet.
struct Reader {
    script: Vec<char>,
    tokens: Vec<Token>,
    /// The words that end the texts announced on this line by `<<`, and whether
    /// tabs may come before them.
    here: Vec<(String, bool)>,
}

impl Reader {
    fn rest(&self) -> &[char] {
        &self.script[self.tokens.len()..]
    }

    fn peek(&self) -> Option<char> {
        self.rest().first().copied()
    }

    fn sees(&self, text: &str) -> bool {
        let mut rest = self.rest().iter();
        text.chars().all(|c| rest.next() == Some(&c))
    }

    /// Reads this many characters, or up to the end.
    fn take(&mut self, count: usize, token: Token) {
        let end = (self.tokens.len() + count).min(self.script.len());
        self.tokens.resize(end, token);
    }

    /// Reads up to this character, included.
    fn take_through(&mut self, last: char, token: Token) {
        let found = self.rest().iter().position(|c| *c == last);
        self.take(found.map_or(usize::MAX / 2, |at| at + 1), token);
    }

    fn commands(&mut self, until: Until) {
        // Whether the next word is the name of a command.
        let mut starts = until != Until::ListClosed;
        let mut in_test = false;
        let mut redirected = false;
        // The `case` that are open, and whether a pattern comes next.
        let (mut cases, mut awaits_in, mut in_pattern) = (0, false, false);
        while let Some(next) = self.peek() {
            match next {
                '\n' => {
                    self.take(1, Token::Plain);
                    self.here_texts();
                    starts = until != Until::ListClosed;
                }
                c if c.is_whitespace() => self.take(1, Token::Plain),
                '\\' if self.sees("\\\n") => self.take(2, Token::Plain),
                '#' => {
                    let line = self.rest().iter().take_while(|c| **c != '\n').count();
                    self.take(line, Token::Comment);
                }
                ')' if in_pattern => {
                    self.take(1, Token::Plain);
                    (in_pattern, starts) = (false, true);
                }
                ')' => {
                    self.take(1, Token::Plain);
                    if until != Until::End {
                        return;
                    }
                }
                '(' if in_test || in_pattern => self.take(1, Token::Plain),
                '(' if self.script[..self.tokens.len()].ends_with(&['=']) => {
                    self.take(1, Token::Plain);
                    self.commands(Until::ListClosed);
                }
                '(' if self.sees("()") => {
                    self.take(2, Token::Plain);
                    starts = true;
                }
                '(' if self.sees("((") => {
                    self.nested('(', ')');
                    starts = false;
                }
                '(' => {
                    self.take(1, Token::Plain);
                    self.commands(Until::Closed);
                    starts = false;
                }
                ';' if self.sees(";;") => {
                    self.take(2, Token::Plain);
                    (in_pattern, starts) = (cases > 0, true);
                }
                '&' if self.sees("&>") => {
                    self.take(2, Token::Plain);
                    redirected = true;
                }
                ';' | '|' | '&' => {
                    self.take(1, Token::Plain);
                    starts = !in_test;
                }
                '<' if self.sees("<<") && !self.sees("<<<") => self.announce_here_text(),
                '<' | '>' if self.rest().get(1) == Some(&'(') => {
                    self.take(2, Token::Plain);
                    self.commands(Until::Closed);
                    redirected = false;
                }
                '<' | '>' => {
                    let sign = |c: &&char| matches!(**c, '<' | '>' | '&');
                    let length = self.rest().iter().take_while(sign).count();
                    self.take(length, Token::Plain);
                    redirected = !in_test;
                }
                _ => {
                    let word = self.word_ahead();
                    let mut token = Token::Plain;
                    if redirected {
                        redirected = false;
                    } else if in_test && word.starts_with("]]") {
                        in_test = false;
                        self.take(2, Token::Plain);
                        continue;
                    } else if word == "esac" && (in_pattern || starts) {
                        cases -= i32::from(cases > 0);
                        (in_pattern, starts) = (false, false);
                    } else if awaits_in && word == "in" {
                        (awaits_in, in_pattern) = (false, true);
                    } else if starts && !in_pattern {
                        match word.as_str() {
                            "if" | "then" | "elif" | "else" | "while" | "until" | "do" | "!"
                            | "{" | "}" | "fi" | "done" | "time" => {}
                            "for" | "function" => starts = false,
                            "case" => {
                                cases += 1;
                                (awaits_in, starts) = (true, false);
                            }
                            "[[" => (in_test, starts) = (true, false),
                            // The number of a stream, as in `3>&1`.
                            _ if word.bytes().all(|b| b.is_ascii_digit())
                                && matches!(self.rest().get(word.len()), Some('<' | '>')) => {}
                            _ if let Some(length) = assignment(&word) => {
                                self.take(length, Token::Plain);
                            }
                            _ => (token, starts) = (Token::Command, false),
                        }
                    } else if word.len() > 1 && word.starts_with('-') {
                        token = Token::Option;
                    }
                    self.word(token, in_test);
                }
            }
        }
    }

    /// The next word as it is written, up to its end or its first expansion.
    fn word_ahead(&self) -> String {
        let inside = |c: &&char| !ends_word(**c);
        self.rest().iter().take_while(inside).collect()
    }

    /// The rest of a word, with its quotes and its expansions. In a test, it only
    /// ends at a space: the others belong to a regular expression.
    fn word(&mut self, token: Token, in_test: bool) {
        while let Some(next) = self.peek() {
            match next {
                c if c.is_whitespace() || (!in_test && ends_word(c)) => return,
                '\'' => {
                    self.take(1, Token::Quoted);
                    self.take_through('\'', Token::Quoted);
                }
                '"' => self.double_quotes(),
                '\\' => self.take(2, token),
                '$' => self.expansion(token),
                _ => self.take(1, token),
            }
        }
    }

    fn double_quotes(&mut self) {
        self.take(1, Token::Quoted);
        while let Some(next) = self.peek() {
            match next {
                '"' => return self.take(1, Token::Quoted),
                '\\' => self.take(2, Token::Quoted),
                '$' => self.expansion(Token::Quoted),
                _ => self.take(1, Token::Quoted),
            }
        }
    }

    /// What starts with `$`. The commands inside have their own tokens.
    fn expansion(&mut self, token: Token) {
        if self.sees("$((") {
            self.take(1, token);
            self.nested('(', ')');
        } else if self.sees("$(") {
            self.take(2, Token::Plain);
            self.commands(Until::Closed);
        } else if self.sees("${") {
            self.take(1, token);
            let before = self.tokens.len();
            self.nested('{', '}');
            self.tokens[before..].fill(token);
        } else {
            self.take(1, token);
        }
    }

    /// Up to the character that closes the first one.
    fn nested(&mut self, open: char, close: char) {
        let mut depth = 0;
        while let Some(next) = self.peek() {
            self.take(1, Token::Plain);
            depth += i32::from(next == open) - i32::from(next == close);
            if depth == 0 {
                return;
            }
        }
    }

    fn announce_here_text(&mut self) {
        let tabs = self.sees("<<-");
        self.take(if tabs { 3 } else { 2 }, Token::Plain);
        while self.peek() == Some(' ') {
            self.take(1, Token::Plain);
        }
        let start = self.tokens.len();
        self.word(Token::Plain, false);
        let word = self.script[start..self.tokens.len()].iter();
        let end = word.filter(|c| !matches!(c, '\'' | '"' | '\\')).collect();
        self.here.push((end, tabs));
    }

    /// The texts announced on the line that has just ended.
    fn here_texts(&mut self) {
        for (end, tabs) in std::mem::take(&mut self.here) {
            while self.peek().is_some() {
                let line = self.rest().iter().take_while(|c| **c != '\n').count();
                let text: String = self.rest()[..line].iter().collect();
                let text = if tabs {
                    text.trim_start_matches('\t')
                } else {
                    &text
                };
                let last = text == end;
                self.take(line, if last { Token::Plain } else { Token::Quoted });
                if last {
                    break;
                }
                self.take(1, Token::Plain);
            }
        }
    }
}

fn ends_word(c: char) -> bool {
    c.is_whitespace() || ";|&()<>".contains(c)
}

/// The length of `name=`, `name+=` or `name[key]=` at the start of a word.
fn assignment(word: &str) -> Option<usize> {
    let (name, _) = word.split_once('=')?;
    let bare = name.strip_suffix('+').unwrap_or(name);
    let bare = bare.split_once('[').map_or(bare, |(bare, _)| bare);
    let valid = !bare.is_empty() && bare.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
    valid.then(|| name.chars().count() + 1)
}
