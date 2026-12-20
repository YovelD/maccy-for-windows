# Architecture et parité de Maccy pour Windows

Les sources de référence restent celles de la version 2.9.1 dans les dossiers voisins. La nouvelle version utilise Rust stable, édition 2024, et cible Windows x64 MSVC. La série 3.0 utilise un profil distinct, conservé par la version 3.0.3. Le quatrième composant du paquet Store reste à zéro. Voir le [bilan fonctionnel de la version 3.0.2](docs/features.md) et les [mesures de défilement](PERFORMANCE.md).

## Choix techniques

| Besoin | Mise en œuvre | Raison |
| --- | --- | --- |
| Fenêtres, presse-papiers, Shell, WinRT | `windows` et `windows-sys` du projet windows-rs | Les projections typées facilitent COM et WinRT. Les appels Win32 directs conviennent aux procédures de fenêtres et aux structures du Shell. |
| Affichage | Win32, Direct2D et DirectWrite, champs EDIT et dialogues natifs | Les lignes visibles partagent une surface hors écran. Les champs natifs assurent sélection, saisie, curseur et IME. Le programme ne démarre aucun moteur web. |
| Historique | DPAPI, contrat binaire v1, UUID, SHA-256, Base64 et zeroize | Les fichiers restent lisibles par la version de référence. Les empreintes servent à comparer les contenus. Les tampons intermédiaires de sérialisation en clair sont effacés. |
| Recherche | regex, fancy-regex et unicode-segmentation | L’expression compilée est réutilisée. Le moteur approximatif suit le calcul de distance et de position du port C#. |
| Images et outils | image, qrcode, rqrr, serde_json | Le décodage, les conversions, les QR et le JSON fonctionnent localement. Seuls les codecs utilisés sont activés. |
| Reconnaissance | Windows.Media.Ocr, langues installées et détection Windows | Le traitement s’effectue sur la machine. Une erreur laisse l’image disponible. |
| Intégrations | Registre utilisateur, Windows Settings, WinHTTP, canal nommé | Les fonctionnalités facultatives utilisent Windows. Aucune base de données ni aucun service supplémentaire à installer. |

Le fichier [Cargo.lock](Cargo.lock) fixe les versions résolues. Le profil Release utilise ThinLTO et le runtime C statique. Les ressources d’icône, le manifeste DPI et les 43 catalogues Windows sont intégrés à la compilation. L’exécution ne dépend ni du dépôt, ni du SDK Windows, ni du framework .NET.

## Du message Windows au contenu

1. [Le point d’entrée](src/main.rs) initialise OLE. [Le profil et le canal local](src/ipc.rs) identifient le compte, la session, l’identité du paquet éventuel et le chemin. La première instance crée le canal. La suivante demande l’ouverture de la fenêtre. La CLI utilise une réponse UTF-8 préfixée par sa longueur. Les deux exécutables Rust sont à déployer ensemble.
2. [La boucle de messages](src/ui.rs) détient l’état mutable. GetMessage attend une notification. Une minuterie de 35 ms regroupe les changements du presse-papiers. Si une application le garde ouvert, Maccy fait au plus 20 tentatives. La maintenance vérifie les expirations et les transferts temporaires toutes les 30 secondes. Les mises à jour portables sont facultatives.
3. [La politique de capture](src/clipboard/policy.rs) traite les marqueurs Windows, les exclusions utilisateur, les formats autorisés et un budget global de 128 Mio. La lecture copie les représentations utiles avant de rendre le presse-papiers. La restauration prépare les allocations avant de le vider et republie le refus de synchronisation cloud en premier parmi les formats de contenu.
4. [Le stockage](src/storage.rs) déduplique par sous-ensemble des empreintes, conserve les épingles et classe les autres entrées. L’index et les contenus sont chiffrés séparément. La [procédure d’import et de récupération](STORAGE.md) décrit le verrouillage, l’écriture durable et les limites.
5. [Le sélecteur](src/ui/picker.rs) charge les métadonnées et les petites images de l’index. [La liste](src/ui/rows.rs) calcule l’ordre, les raccourcis et les hauteurs. [Le dessin](src/ui/paint.rs) commence à la première ligne visible, réutilise les huit polices et garde au plus 64 miniatures. Une fermeture rapide peut conserver la première vue pendant cinq secondes. Le chargement différé des grandes miniatures, la prévisualisation et la réutilisation d’une entrée accèdent à l’original.
6. [Le contrôleur](src/ui/controller.rs) résout les modèles avant tout changement du presse-papiers. Seule une pile active installe le crochet Ctrl+V. Le numéro de séquence et la fenêtre cible sont vérifiés avant le collage. Les traitements OCR, le collage depuis la fenêtre, les transformations du dialogue Smart Paste et les requêtes de mise à jour délèguent le travail à des threads temporaires. Les résultats passent par des canaux Rust.
7. Les [préférences](src/ui/settings.rs) contrôlent les conflits de raccourcis, les limites, les filtres et les mises à jour. La modification d’une épingle est immédiate. Les autres réglages attendent la validation. Le [script de distribution](package.ps1) contrôle le type PE des binaires, les fichiers de licence, l’archive et le manifeste MSIX.

## Correspondance avec la référence

| Référence C# | Modules Rust | Vérification |
| --- | --- | --- |
| History, Clip, TransferFiles | model, storage, clipboard/clip | Import et relecture croisée C# → Rust → C#, variantes Unicode, verrou, profil incomplet, publication interrompue, tri, doublons, conservation et suppression |
| WindowsClipboard, CaptureRules, Desktop, ImageOcr, PasteShortcut | clipboard et ses sous-modules | Formats synthétiques, HTML, RTF, DROPFILES, budgets, exclusions, collage dans EDIT et RichEdit, échanges Word ↔ Excel, pile, recherche OCR et collage de l’image dans Word |
| Search, RowTitleBlock, LanguageDetection, Localization | search, localization, ui/paint | Ordre approximatif, caractères combinés, texte OCR, recherche mixte, intégrité des 43 catalogues |
| SmartActions, SmartPasteWindow, PinEditor, Templates | actions, ui/smart, ui/dialogs | URL, JSON, QR, conversion des images, formulaires, copie en fichier, confidentialité et champs dynamiques |
| Picker, PickerColors, Appearance, SearchCaret | ui/native, picker, paint, rows, tips, shell | Fenêtre réelle sur bureau masqué, navigation et recherche parmi 1 000 entrées, épingles, pile, F2 et rendus synthétiques |
| Controller, PreferencesWindow, Shortcut, StartupRegistration, ReleaseChecker | ui/controller, ui/settings, shortcut, integration | Six pages créées en 43 langues, validation des paramètres, raccourcis et réponses de mise à jour simulées |
| Commands, Instance, Cli | ipc, cli et ui/controller | Restrictions du canal, données UTF-8 et JSON, démarrage avec profil suspendu, recherche par ID, suppression et effacement |
| Store, scripts | package.ps1, build.rs | ZIP portable et contrôle du MSIX x64 de test avec MakeAppx |

## Affichage haute résolution

Le [moteur du sélecteur](src/ui/vector.rs) dessine les formes et les tracés à la résolution de la fenêtre. DirectWrite traite les libellés, les pictogrammes et le texte indicatif de la recherche. Le mode de rendu symétrique lisse les contours dans les deux axes. Les paramètres de géométrie plate évitent de supposer un ordre des sous-pixels de l’écran. Le champ de recherche reste un contrôle EDIT natif pour la saisie et le curseur. Les images, le floutage et les icônes de source sont composés après la fin du dessin Direct2D. Un échec du rendu déclenche une nouvelle passe GDI pour conserver un historique utilisable.

La surface Direct2D est créée à la demande et libérée à la fermeture de l’historique. Aucun moteur de rendu ne tourne au repos. La taille physique du tampon est revérifiée au passage d’un écran à l’autre, même si les dimensions logiques arrondies sont identiques. Les vignettes et les icônes des applications sources tiennent également compte de la résolution. Un [test automatisé](src/ui/bench.rs) vérifie les quatre coins du bouton, le libellé Paste, le pictogramme et l’indication de recherche dans huit rendus. Les [captures comparatives](docs/scaling.md) documentent la correction.

## Aperçu F2 en 3.0.3

Le [volet](src/ui/preview.rs) dispose d’un seul thread de chargement pendant son ouverture. Il effectue la lecture, le déchiffrement, le décodage et la réduction des images. L’ouverture explicite par F2 déclenche immédiatement le chargement. Pour une nouvelle image survolée ou sélectionnée au clavier, le volet utilise d’abord la vignette et attend 42 ms avant de demander le détail. Le délai configuré par l’utilisateur pour l’ouverture automatique reste indépendant.

Un changement de sélection remplace la demande en attente. Un traitement déjà lancé vérifie entre les étapes si sa demande est toujours valide. Le thread de la fenêtre vérifie également l’identité de l’entrée et la version de son contenu avant d’accepter le résultat. Un décodage déjà engagé peut finir après la fermeture, sans réafficher le contenu. Aucun travail périodique ni thread d’aperçu ne reste actif au repos après fermeture.

Le cache de détail garde au plus quatre aperçus réduits à 1 000 pixels sur leur plus grand côté, dans la limite de 8 Mio au total. Il est vidé à la fermeture du volet ou de la fenêtre et lors des modifications d’historique. Il est désactivé en mode présentation. La mémoire temporaire du décodeur, les miniatures de la liste et les surfaces de dessin sont distinctes de ce budget.

Le [dessin](src/ui/paint.rs) limite la surface Direct2D et la mise à jour Windows à la partie gauche lorsqu’un défilement laisse l’aperçu inchangé. Le [test de sélection](src/ui/bench/motion.rs) retarde volontairement la réception des résultats pour contrôler les changements de ligne, l’édition du texte, l’onglet OCR, la fermeture, la réouverture et le mode présentation. Il compare tous les pixels du volet avant et après un défilement.

## Thèmes et piles en 3.0.2

Le [menu natif](src/ui/shell.rs) calcule la couverture du bord des pastilles et des coins de la sélection en pixels physiques. Il mélange la couleur de chaque contour avec le fond réel de la ligne. Le tampon temporaire est libéré après dessin. Le contrôle automatique teste le survol dans les deux sens et six échelles de 100 % à 250 %.

La [zone de clic](src/ui/rows.rs) du bouton vient de la géométrie mesurée au dessin et sert aussi au maintien au premier plan. Les clics conservent les indicateurs Ctrl et Maj transmis par Windows. Une touche de marquage maintenue ne bascule plus la ligne à chaque répétition. La sélection seule ne publie aucune donnée. Entrée ou le bouton déclenche la pile.

## Réouverture et confidentialité

Le sélecteur peut conserver une seule surface initiale d’au plus 1 048 576 pixels pendant cinq secondes après fermeture. La réouverture vérifie la révision des données, les options, l’application cible, le maintien au premier plan, la taille et la résolution du moniteur. L’ordre des lignes, la sélection et la surface sont réutilisés ensemble. Filtrer, faire défiler, modifier la sélection, ouvrir le volet ou changer de thème invalide cette vue. Le mode présentation est exclu de ce cache.

Le mode présentation dessine le contenu flouté sur une surface temporaire et empêche l’aperçu automatique. Les titres des éléments sont également masqués pour les [clients MSAA](src/ui/accessibility.rs). La fermeture invalide les objets d’accessibilité déjà transmis. Le survol et l’ouverture explicite d’un aperçu peuvent révéler le contenu. Le floutage sert à limiter les divulgations accidentelles pendant une présentation.

Le [test de réouverture](src/ui/bench.rs) vérifie la conservation puis la libération de la surface par le message de minuterie, l’invalidation après une nouvelle copie, la fermeture de l’aperçu par F2 et par fermeture du sélecteur, la taille conservée et l’amélioration différée d’une vignette de 72 à 300 pixels.

## Comparaison visuelle

Les [captures et écarts mesurés](docs/visual.md) comparent les deux exécutables avec sept entrées fictives en français, les mêmes raccourcis et les mêmes dimensions. Le [pilote WPF](tests/visual/README.md) utilise les classes d’origine sans modifier les sources C#. Les captures excluent les ombres du gestionnaire de fenêtres. Elles incluent les champs natifs de recherche et d’aperçu.

![Sélecteur Rust et aperçu avec les commandes de l’épingle](docs/picker-preview.png)

![Mode présentation en thème Plum](docs/picker-private.png)

## Couverture et différences restantes

- Le sélecteur reprend les couleurs et les proportions du XAML. L’aperçu affiche des actions traduites sur plusieurs lignes, les données de l’élément et les onglets image et OCR. Les six pages de préférences défilent et se redimensionnent. Le rendu des caractères, les contrôles natifs, les bordures, le focus, les menus et le thème sombre diffèrent encore de WPF. Les captures n’établissent pas une identité pixel par pixel.
- La liste affiche d’abord le PNG de l’index. Un thread charge les originaux des miniatures visibles qui bénéficient d’une résolution supérieure. Les [icônes de source](src/ui/source_icons.rs) utilisent le chemin local enregistré ou le nom d’un processus actif. Le cache conserve jusqu’à 256 résultats et réessaie un échec après une minute. Les chemins réseau sont écartés. Le décodage reste limité à 64 millions de pixels et à la première image des animations.
- Les [expressions](src/patterns.rs) prennent en charge les références arrière, assertions avant et arrière et groupes atomiques usuels. La syntaxe de .NET n’est pas reproduite intégralement. Les groupes d’équilibrage ne sont pas pris en charge. Les limites des règles de confidentialité sont détaillées dans [STORAGE.md](STORAGE.md). Les moteurs de segmentation, de mise en forme JSON et de QR peuvent produire un résultat différent.
- Les contrôles couvrent les raccourcis usuels, les noms WPF et les touches multimédias, les six pages en 43 langues, un rendu de droite à gauche et le fournisseur MSAA. Narrateur en session interactive, toutes les dispositions physiques de clavier et les changements de DPI entre plusieurs moniteurs restent à valider.
- Les écritures synchronisées de l’index, la mise à jour du champ de texte natif et la génération initiale de miniature à la capture occupent encore le thread de la fenêtre. Une copie volumineuse ou un disque lent peut retarder une interaction. Les [mesures](PERFORMANCE.md) distinguent l’ouverture de la liste de la persistance d’une copie.
- Les [tests de collage](tests/office/README.md) sont indépendants des tests de performance. La station privée a été refusée par Windows avec l’erreur 5. Les essais Win32 et Office utilisent le presse-papiers de la session avec sauvegarde en mémoire et restauration conditionnelle. Les essais dans l’Explorateur, le démarrage de session, les mises à jour réseau et le redémarrage du Shell restent à faire en conditions réelles.
- Le MSIX de test a sa propre identité. L’installation en mise à niveau, la signature, Windows App Certification Kit et la validation Partner Center relèvent du circuit éditeur. Les versions ARM64 et x86 ne sont pas livrées.

## Contrôle avant publication

Depuis le dossier `rust/`, vérifiez la mise en forme, les diagnostics et les tests ordinaires. Les scénarios nécessitant une fenêtre, les fichiers de référence ou un pack OCR sont séparés. Le client et le serveur doivent utiliser le même compte Windows. Les comparaisons supposent que la version C# et sa CLI sont compilées dans `Maccy/bin/Release/net481`. Windows PowerShell 5.1 et .NET Framework 4.8.1 servent aux contrôles de compatibilité sur le poste de développement.

```powershell
. ./dev.ps1
cargo fmt --all -- --check
cargo clippy --all-targets --locked -- -D warnings
cargo test --locked --all-targets
cargo build --locked --release --bins
cargo test --locked --release --lib -- --include-ignored --nocapture --test-threads=1
cargo run --locked --release --example bench_cli -- --both
./package.ps1 -LocalTest
```

La commande `cargo run --locked --release --example native` demande une station entièrement privée. Le [script de collage](test-paste.ps1) exige l’option explicite `-DesktopClipboard` pour utiliser le presse-papiers de la session. Ajoutez `-Stacks` pour les piles et `-Office` pour les documents Word et Excel. Consultez les [précautions](tests/office/README.md).

Pour la recette manuelle, utilisez une session Windows de test, des données fictives et une copie du profil. Vérifiez le raccourci global, la reprise après redémarrage d’Explorer, le collage riche et brut dans le Bloc-notes, Word et Excel, la pile, l’expiration, les exclusions d’applications et les transferts temporaires. Pour le Store, vérifiez également le démarrage, l’alias CLI et le profil dans le dossier du paquet.
