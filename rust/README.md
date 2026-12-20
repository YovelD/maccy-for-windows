# Maccy for Windows · Rust 3.0.3

Gestionnaire de presse-papiers Windows x64, édition native indépendante et non officielle de Maccy. Les deux programmes fonctionnent sans .NET, WebView ou service distant.

## Première utilisation

1. Quittez l’ancienne version depuis son menu. Extrayez le ZIP dans un nouveau dossier et lancez **Maccy.exe**. L’application attend dans la zone de notification. La version 3.0.3 réutilise automatiquement le profil Rust des versions 3.0 précédentes.
2. Copiez du texte puis ouvrez l’historique avec **Ctrl+Maj+C**. Tapez pour filtrer et déplacez-vous avec les flèches. Entrée copie la sélection. Alt+Entrée colle dans l’application précédente. Alt+Maj+Entrée inverse le mode de mise en forme au collage.
3. Le bouton de palette propose Système, Clair, Sombre, Sage et Plum. Faites glisser la barre pour déplacer la fenêtre. La punaise la maintient au premier plan. Échap la masque.
4. Cliquez avec le bouton droit sur l’icône de notification pour ouvrir les préférences, suspendre la capture, ignorer une copie, activer le mode présentation ou quitter. Relancer le programme ouvre la fenêtre de l’instance active.

| Raccourci initial | Action |
| --- | --- |
| Ctrl+1 à Ctrl+9 | Copier l’une des neuf premières entrées non épinglées |
| Alt+1 à Alt+9 | Coller une entrée numérotée |
| Ctrl+N, Ctrl+P, Page suivante, Page précédente | Sélectionner la ligne suivante, précédente, dernière ou première |
| Alt+P | Épingler ou détacher |
| Alt+↑ ou Alt+↓ | Réordonner les épingles. Le glisser-déposer fonctionne aussi sans recherche |
| F2 | Afficher ou masquer le volet de prévisualisation |
| Ctrl+F2 | Modifier le texte, l’alias ou les options d’une épingle |
| Ctrl+K | Ouvrir le collage intelligent pour la sélection |
| Ctrl+Espace ou Ctrl+clic | Marquer ou démarquer dans l’ordre. Activez ensuite la pile avec Entrée |
| Ctrl+U | Vider la recherche |
| Alt+Suppr | Supprimer l’entrée |
| Ctrl+Maj+Suppr | Effacer les éléments non épinglés |
| Ctrl+Maj+Retour arrière | Effacer tout l’historique, épingles comprises |
| Ctrl+, | Ouvrir les préférences |

Les options de collage automatique et de suppression de la mise en forme inversent les valeurs par défaut. Une copie individuelle conserve ses formats disponibles. Si Windows refuse le collage automatique, utilisez Ctrl+V dans la destination.

### Coller plusieurs éléments dans l’ordre

1. Marquez au moins deux lignes avec **Ctrl+clic** ou **Ctrl+Espace**. Les numéros indiquent l’ordre de collage. Vous pouvez effectuer une recherche entre deux marquages.
2. Cliquez sur **Démarrer la pile** (*Start stack*) ou appuyez sur **Entrée**. Avant cette étape, le presse-papiers contient encore la copie précédente.
3. Appuyez sur **Ctrl+V** une fois par élément. Si le collage automatique est activé, le premier élément est déjà collé. Pour une pile de trois éléments, il reste alors deux Ctrl+V.

Après le dernier élément, Ctrl+V répète normalement la dernière copie. Pour annuler une pile active, rouvrez l’historique, faites une nouvelle copie ou utilisez le menu de l’icône de notification.

Avec F2, le volet de droite permet de copier le texte reconnu, d’utiliser le collage intelligent, de modifier les entrées compatibles, d’épingler ou de supprimer. Faites glisser son bord droit pour changer sa largeur. Les images avec OCR proposent deux vues, l’image et le texte reconnu.

Pendant le défilement, le volet affiche d’abord la vignette disponible. L’image détaillée apparaît quand la sélection se stabilise. Le collage conserve la qualité de l’original. Fermer le volet ou l’historique libère le cache des aperçus détaillés.

Pour créer un modèle, épinglez un texte puis activez le mode modèle dans l’éditeur. Les champs `{date}` et `{time}` sont automatiques. Les autres, par exemple `{nom}`, sont demandés une seule fois par pile, dans la limite de douze. Le champ des applications permet de donner priorité à une épingle lorsque la destination correspond à un nom de processus.

Le collage intelligent peut reformater du texte ou du JSON, nettoyer les paramètres de suivi des liens, créer et lire des codes QR, convertir une image, récupérer du texte OCR ou copier des chemins. Les images exportées et les codes QR peuvent être enregistrés en PNG, JPEG ou WebP. Vérifiez le résultat avant de réutiliser un lien signé.

## Confidentialité et migration

- L’édition portable utilise `%LOCALAPPDATA%\Maccy\History-Rust`. L’édition Store emploie `History-Rust` dans le stockage local du paquet. Chaque édition importe uniquement son propre dossier voisin `History` lorsque le nouveau dossier est absent. Le premier lancement nécessite temporairement assez de place pour les deux historiques.
- L’import prend le verrou de session de l’ancien profil. Il lit l’index, copie les fichiers chiffrés référencés dans un dossier provisoire puis renomme ce dossier. Si l’ancien programme est encore ouvert, quittez-le avant de réessayer. En cas d’erreur, conservez les dossiers et faites-en une copie de sauvegarde avant toute intervention.
- **Les deux profils évoluent ensuite séparément.** Revenir à l’exécutable C# retrouve l’ancien historique. Effacer ou laisser expirer une entrée dans Rust n’efface aucune copie conservée par C#, Windows, une sauvegarde ou une autre application. Ne lancez pas simultanément les deux gestionnaires.
- Si vous définissez `MACCY_HISTORY_DIRECTORY`, le chemin désigne directement le profil utilisé en lecture et écriture. L’import automatique est alors désactivé. Choisissez un dossier temporaire vide pour les essais.
- Si l’ancienne édition portable se lançait à l’ouverture de session, désactivez cette option dans C# avant de la réactiver dans Rust. Les deux éditions portables partagent la même entrée de démarrage Windows. L’import du profil laisse son chemin inchangé.
- L’index et les contenus sont protégés par DPAPI pour le compte Windows courant. Un programme lancé sous le même compte peut accéder aux données, notamment via le client CLI. La protection sur disque ne masque pas les éléments visibles, les données en mémoire ou le presse-papiers Windows.
- Les exclusions Windows, les filtres par application, les formats ignorés et les expressions d’exclusion sont traités avant la conservation. Une expression .NET incompatible bloque la capture par précaution. Vérifiez les règles dans Confidentialité. Le mode présentation floute les éléments jusqu’au survol, remplace les titres accessibles par le type et le rang, et désactive la prévisualisation automatique. Une action explicite peut révéler le contenu. Lorsque vous filtrez les applications, une copie dont la source reste inconnue est ignorée.
- À la fermeture de l’historique, une vue initiale inchangée peut rester en mémoire cinq secondes pour accélérer une nouvelle ouverture. Le mode présentation exclut cette réutilisation.
- Le texte des images est reconnu localement avec les langues OCR installées. La vérification facultative des versions portables contacte GitHub avec le dépôt et la version de l’application. Le Store gère ses propres mises à jour.
- Le glisser-déposer d’une image et la copie sous forme de fichier texte créent des fichiers temporaires **en clair**. Utilisez-les dans les deux minutes. Le nettoyage est périodique, au démarrage et à la fermeture normale. Un fichier explicitement enregistré ou déposé ailleurs reste dans sa destination.

## PowerShell

`Maccy.Cli.exe` démarre l’application si nécessaire. Les réponses sont du JSON UTF-8. Les numéros commencent à 1. La commande `get` contient des données privées, y compris les formats en Base64. Les commandes de suppression agissent immédiatement.

```powershell
.\Maccy.Cli.exe capture
.\Maccy.Cli.exe capture pause
.\Maccy.Cli.exe capture resume
.\Maccy.Cli.exe capture skip-next
.\Maccy.Cli.exe get 1 | ConvertFrom-Json
.\Maccy.Cli.exe get selected
.\Maccy.Cli.exe select 1
```

Utilisez `delete NUMBER` ou `delete ID` pour une entrée, `clear` pour les éléments non épinglés et `clear --all` pour tous les éléments. Une erreur renvoie un code de sortie non nul.

## Compilation depuis le dépôt

Depuis le dossier `rust/`, avec Rust stable x64 MSVC, les outils C++ de Visual Studio, le SDK Windows et PowerShell 7, exécutez les commandes suivantes. Le script de développement reconnaît aussi une chaîne locale placée dans `.tools`. Les fichiers d’origine du dépôt fournissent l’icône, le manifeste, les catalogues et les visuels Store.

```powershell
. ./dev.ps1
cargo build --locked --release --bins
cargo test --locked
./package.ps1 -LocalTest
```

Les binaires Cargo sont `target/release/Maccy.exe` et `target/release/maccy-cli.exe`. Le script de distribution renomme le second en `Maccy.Cli.exe`. Le ZIP et les sommes SHA-256 sont dans `dist/`. L’option `-LocalTest` produit également un MSIX de test non signé. Pour une soumission, remplacez cette option par les paramètres `-IdentityName`, `-Publisher`, `-PublisherDisplayName` et `-DisplayName` avec les valeurs exactes de Partner Center. Vérifiez la version et l’identité avant toute mise à jour. La signature et la certification restent des étapes de publication distinctes.

## Crédits

Licence MIT. Icônes et traductions issues de Maccy 2.8.0, par Alex Rodionov et les contributeurs de Maccy. Les licences des dépendances sont dans THIRD-PARTY-NOTICES.txt de la distribution. Les notes d’architecture, les tests et les différences connues se trouvent dans le dossier `rust/` du dépôt.
