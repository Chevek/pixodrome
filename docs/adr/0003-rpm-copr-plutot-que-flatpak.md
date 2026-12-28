# Distribution en RPM par COPR plutôt qu'en Flatpak

L'application pilote `dnf`, les pilotes et Secure Boot, ce que le bac à sable de Flatpak gêne. Elle est distribuée en RPM dans un COPR, ce qui remplace aussi le `git pull` automatique de l'ancien script.

Au 28/12/2026, le RPM se construit (`packaging/build-rpm.sh`), mais le COPR n'est pas ouvert : étape 8 de la [feuille de route](../feuille-de-route.md).
