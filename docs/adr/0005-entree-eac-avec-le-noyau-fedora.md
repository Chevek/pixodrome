# Easy Anti-Cheat v2 passe par une entrée de démarrage avec le noyau Fedora

> Remplacé en partie par l'[ADR 0011](0011-une-seule-cle-locale-enrolee-en-mok.md) (28/12/2026) : la clé personnelle dans « db », pour signer CachyOS. Le reste est valable.

EAC v2 exige un noyau signé par une clé reconnue d'Epic : un noyau CachyOS signé localement est refusé. L'utilisateur garde donc CachyOS au quotidien et choisit une entrée séparée, avec le noyau Fedora, pour ces jeux. Epic décrit lui-même cette organisation.

Un crochet `kernel-install`, `system/97-pixodrome-eac.install`, tient l'entrée à jour. Pour NVIDIA, voir l'ADR 0006.

## Considered Options

- **Signer le noyau CachyOS** : utile pour Secure Boot, sans effet pour EAC v2.
- **`linux-cachyos-eac`** : voir l'ADR 0009, qui l'écarte et prévoit le noyau OGC.
- **Clé MOK** : EAC v2 refuse toute MOK inconnue, même inutilisée. La clé personnelle allait donc dans la base « db » du firmware, au prix d'un passage par le Setup Mode. Elle est retirée depuis l'ADR 0011.
