# L'assistant root ne reçoit que des identifiants

Les commandes s'exécutent en root, alors que l'interface tourne avec les droits de l'utilisateur. L'interface transmet donc à un petit programme lancé par polkit de simples identifiants de modification ; il lit les commandes dans le `modifications.toml` installé, qui appartient à root. Une interface compromise ne peut ainsi pas faire exécuter une commande arbitraire.
