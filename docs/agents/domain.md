# Documents du domaine

Pour toute skill qui explore ce dépôt : ce qu'il faut lire avant, et comment s'en servir.

Un seul contexte : un glossaire à la racine, et les ADR dans un seul dossier.

## À lire avant d'explorer

- `GLOSSARY.md` : le vocabulaire, avec le mot anglais du code pour chaque terme.
- `docs/adr/` : les ADR qui touchent le sujet. Leur titre dit la décision.
- `docs/architecture.md` : où est chaque chose dans le code.
- `docs/feuille-de-route.md` : ce qui est décidé mais pas encore fait.

## Employer le vocabulaire

Un titre de ticket, une proposition, un nom de test ou un message emploient le terme de `GLOSSARY.md`, jamais un synonyme de sa ligne « Avoid ». S'il manque un terme, le noter pour `/domain-modeling`, ou se demander si le mot est utile.

## Signaler un conflit avec un ADR

Une proposition qui contredit un ADR le dit, au lieu de passer outre : « Contredit l'ADR 0004 (Terra à la place de RPM Fusion), à rouvrir parce que… ». Seul le mainteneur change une décision. Un ADR garde ses raisons : n'en corriger que l'état, les liens et les faits datés.
