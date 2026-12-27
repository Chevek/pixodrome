# Règles de relecture

Pour la personne ou l'agent qui relit un changement. Seulement ce qu'aucun outil ne peut vérifier : le reste va dans `tools/check.sh`.

## Messages

- **Un message sur un résultat reste vrai dans chaque cas qui y mène** : échec, refus, étape non commencée après une interruption. Retrouver ces cas dans le code qui appelle, et chercher les phrases voisines qui ont le même défaut.
  Exemple : « kernel-cachyos-default did not succeed » s'affichait aussi quand l'étape n'avait pas commencé ; « is not done » convient aux deux.
