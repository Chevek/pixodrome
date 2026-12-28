# shellcheck shell=sh
# Installed in /etc/profile.d: in a new terminal, recalls the choices that this user
# saved with pixodrome-cli before a restart. The program decides whether there is
# something to recall. Silent for scp and the scripts, and starts nothing for the
# others. It is read by the shell of the user: no variable, no exit.
case $- in
    *i*)
        # shellcheck disable=SC3067  # dash and ksh know -O too
        if [ -t 1 ] && [ -O "${XDG_STATE_HOME:-${HOME-}/.local/state}/pixodrome/resume.json" ]; then
            pixodrome-cli reminder < /dev/null 2> /dev/null || :
        fi
        ;;
esac
