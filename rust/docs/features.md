# Maccy pour Windows 3.0.2 · Vérifications du 20 décembre 2026

Les essais comparent la version Rust x64 au [guide Windows](../../docs/GUIDE.md) et à la référence C# 2.9.1. Ils utilisent des profils et documents fictifs. Le [journal Release](rust-3.0.2.txt) contient 68 tests de bibliothèque réussis, y compris les 13 essais optionnels. Le [test du client CLI](../src/cli.rs) a aussi réussi en Release. Les [essais de collage](paste-tests.txt) forment une campagne indépendante.

## Pastilles et piles

| Menu avant | Menu 3.0.2 | Menu 3.0.2 sombre |
| --- | --- | --- |
| ![Contour en escalier à 100 %](themes-before.png) | ![Contour lissé à 100 %](themes-96-Light.png) | ![Contour lissé à 125 %](themes-120-Dark.png) |

Le [test du menu](../src/ui/shell.rs) dessine les cinq pastilles sur deux fonds et simule les DPI de 100, 125, 150, 175, 200 et 250 %. Il vérifie la couleur au centre, le fond aux angles et les teintes de transition du contour lorsque le contraste permet de les distinguer. L’ancien tracé GDI échouait dès 100 % avec zéro pixel intermédiaire. Les 60 cas passent après correction. Autres captures à [150 %](themes-144-Light.png) et [200 %](themes-192-Dark.png).

![Deux éléments marqués dans l’ordre inverse des lignes](picker-stack.png)

**Marquer ne lance pas la pile.** Choisir **Démarrer la pile** ou **Entrée**. Par défaut, le premier Ctrl+V colle le numéro 1. Avec le collage automatique, le numéro 1 se colle au démarrage et le premier Ctrl+V colle le numéro 2. À la fin de la pile, Windows conserve le dernier élément.

Le [pilote de piles](../tests/office/Stacks.cs) contrôle les numéros et les noms via l’interface d’accessibilité MSAA. Il compare le texte réellement reçu dans EDIT et l’incrément du compteur de chaque entrée. Pour la souris, il envoie les messages Windows de clic au sélecteur. Les frappes de collage utilisent SendInput. Le pilote attend la fin du marquage avant le clic pour éviter que Windows traite celui-ci avant les dernières frappes. Il ne consulte pas le contenu du presse-papiers entre deux collages.

| Marquage et démarrage | Collage automatique | Entrée dans la destination | Résultat |
| --- | --- | --- | --- |
| Ctrl+Espace puis Entrée | Désactivé | 4 Ctrl+V successifs | 1, 2, 3, 4 une seule fois |
| Ctrl+clic puis bouton | Désactivé | Ctrl maintenu et 4 pressions sur V en rafale | 1, 2, 3, 4 une seule fois |
| Ctrl+Espace puis Entrée | Activé | Premier automatique et 3 Ctrl+V successifs | 1, 2, 3, 4 une seule fois |
| Ctrl+clic puis bouton | Activé | Premier automatique puis Ctrl maintenu et 3 pressions sur V | 1, 2, 3, 4 une seule fois |
| Réouverture de la fenêtre puis Échap | Désactivé | 2 Ctrl+V | Pile annulée, première copie répétée |
| Recherche entre deux marquages puis Entrée | Désactivé | Collages dans deux cellules Excel | Deux textes Word reçus dans l’ordre |

## Contrôles par fonctionnalité

La mention **Session** indique un essai avec le presse-papiers Windows. **Bureau privé** indique des fenêtres Win32 sur un bureau masqué. **Automatisé** désigne des contrôles de logique, de formats, de rendu en mémoire ou de fichiers temporaires. Chaque résultat se limite aux scénarios indiqués.

| Fonction | Résultat vérifié | Méthode |
| --- | --- | --- |
| Surveillance du presse-papiers | Notification reçue, écriture chiffrée, lecture du contenu via le client | [Session](../examples/native/e2e.rs) |
| Texte Unicode, HTML, RTF, fichiers | Conservations des formats, fragments HTML, aperçu RTF, liste DROPFILES et refus des offsets non valides | [Automatisé](../src/clipboard/clip.rs) |
| Types de contenu et pause | 16 combinaisons sur une même copie contenant texte, image et fichier. Les formats complémentaires suivent les exclusions | [Automatisé](../src/clipboard/policy.rs) |
| Exclusions et confidentialité | Listes d’applications, propriétaire inconnu, identifiants de formats, opt-out Windows, indicateur local, règles malformées et limites des expressions | [Automatisé](../src/clipboard/policy.rs) |
| Sauvegarde et migration | Aller-retour avec la référence C#, import unique et indépendant, verrou, échec de publication, index tronqué, contenu manquant et suppression retardée | [Automatisé](../src/storage/tests.rs) |
| Conservation et doublons | Limite, tri par nombre de copies, dates calendaires, épingles, conservation des formats riches et nettoyage des transferts | [Automatisé](../src/storage/tests.rs) |
| Recherche | Classement, repli entre moteurs, expressions régulières, correspondances OCR et graphèmes Unicode | [Automatisé](../src/search.rs) |
| Historique de 1 000 entrées | Réouverture, nouvelle sélection, défilement, filtrage, icônes de sources et vignettes | [Bureau privé](../PERFORMANCE.md) |
| Raccourci global et focus | Ouverture par Ctrl+Alt+F11 configuré, retour au document et raccourci d’épingle Ctrl+F7 | [Session](../tests/office/RustOffice.cs) |
| Navigation et suppression | Flèches, Ctrl+N/P, Page précédente/suivante, Ctrl+U, Alt+Suppr, effacement partiel et total | [Bureau privé](../src/ui/bench/features.rs) |
| Épingles | Épingler, détacher, déplacer au clavier ou à la souris, priorité par application, placement en bas et alias | [Bureau privé](../src/ui/bench/features.rs) |
| Édition | Ctrl+F2, modification d’une entrée puis d’une épingle, identité préservée et collage du nouveau texte en A5 et A6 | [Session](../tests/office/RustOffice.cs) |
| Modèles | Valeurs locales, noms Unicode, dédoublonnage des champs, saisie dans le dialogue et refus CLI si une saisie est nécessaire | [Automatisé](../src/actions/templates.rs) et [bureau privé](../src/ui/bench.rs) |
| Collage riche et brut | EDIT, RichEdit, Word vers Excel, Excel vers Word, restauration de formats d’une épingle via la CLI | [Session](paste-tests.txt) |
| Piles | Recherche, retrait et réordonnancement des marques, zone de clic traduite, quatre séquences, annulation et deux cellules Excel | [Bureau privé](../src/ui/bench/features.rs) et [session](paste-tests.txt) |
| OCR et images | Reconnaissance locale du texte fictif, recherche puis collage de l’image dans Word | [Session](../tests/office/RustOffice.cs) |
| Collage intelligent de texte | Minuscules dans le dialogue, majuscules, espaces, lignes, JSON, nettoyage d’URL, chemins et noms de fichiers | [Bureau privé](../src/ui/bench.rs) et [automatisé](../src/actions.rs) |
| Collage intelligent d’images | Taille réduite, JPEG, PNG, WebP, Base64, génération et lecture QR, texte OCR, maintien du marqueur de confidentialité | [Automatisé](../src/actions/images.rs) |
| Affichage de l’historique | Bouton Paste, icône et recherche à quatre échelles, changement de palette sans perdre la recherche, cinq positions et maintien au premier plan | [Rendus](scaling.md) et [bureau privé](../src/ui/bench/features.rs) |
| Aperçu et présentation | Déclenchement différé, fermeture F2, redimensionnement, masquage de l’aperçu au changement de ligne, pas de réutilisation d’une image privée | [Bureau privé](../src/ui/bench.rs) |
| Préférences | Six pages en 43 langues. 25 cases vérifiées isolément, listes de tri, recherche, thèmes, icônes et surlignage, validation des bornes et conflits de raccourcis | [Bureau privé](../src/ui/settings.rs) |
| Accessibilité | Noms et numéros de pile lus depuis un autre processus, sélection, masquage des données et invalidation des objets à la fermeture | [Session](../tests/office/Stacks.cs) et [automatisé](../src/ui/accessibility.rs) |
| Client CLI et canal local | Commandes invalides, capture, pause, reprise, copie suivante, lecture par rang, ID et sélection, suppression, effacements, réponses Unicode et accès au canal | [Bureau privé](../examples/bench_cli.rs) et [automatisé](../src/ipc.rs) |
| Zone de notification | Création des quatre icônes, message de clic, ouverture de l’historique | [Bureau privé](../src/ui/bench.rs) |
| Démarrage et mises à jour | Commande de démarrage Unicode avec espaces, validation du dépôt et filtrage des versions | [Automatisé](../src/integration.rs) |

## Limites de la campagne

- Une session Windows x64 et des échelles simulées. Les déplacements entre écrans de DPI différents, les dispositions de clavier physiques, le contraste élevé et le parcours complet avec Narrateur restent à vérifier.
- Aucun changement des réglages de démarrage de la session, aucun redémarrage d’Explorer et aucune installation Store. L’affichage réel des notifications, les sons et les requêtes de mise à jour sur le réseau restent à vérifier.
- Les essais de déplacement d’épingles, de fichiers temporaires et d’export d’images ne couvrent pas un dépôt d’image dans l’Explorateur ou une application tierce. Les annulations de pile par nouvelle copie ou depuis le menu de notification ne sont pas incluses dans le parcours interactif.
- Les différences avec WPF et les limites des expressions .NET sont détaillées dans [l’architecture](../ARCHITECTURE.md). Le MSIX local reste à signer et à certifier avant publication.
