# Comparaison sur profils synthétiques

## Défilement avec F2 · Rust 3.0.3

Le [banc de défilement F2](docs/preview.md) compare les versions Rust 3.0.2 et 3.0.3 sur les mêmes images chiffrées de 2 560 × 1 440 pixels. Le temps de réponse médian passe de 71,77 à 8,19 ms au survol d’une image et de 7,77 à 3,65 ms par cran de molette avec un aperçu fixe. La vignette est visible pendant le chargement de l’image détaillée. Sur une nouvelle image hors cache, le rendu détaillé arrive après 116,35 ms en médiane. Le [journal Release](docs/rust-3.0.3.txt) regroupe les 71 tests de bibliothèque de cette version.

## Nouvelle campagne du 20 décembre 2026 · Rust 3.0.2

Même protocole, sur le même poste. Les [mesures WPF](docs/csharp-3.0.2.txt), les [68 tests Rust en Release](docs/rust-3.0.2.txt) et les [compteurs des processus](docs/processes-3.0.2.json) ont été produits par `compare.ps1 -SkipBuild`.

| Mesure | C# 2.9.1 | Rust 3.0.2 |
| --- | ---: | ---: |
| Démarrage jusqu’à la première attente Windows, médiane | 149,63 ms | 36,64 ms |
| Première réponse de `capture` depuis le lancement, médiane | 493,41 ms | 57,25 ms |
| Lecture suivante par `get 1`, médiane | 77,97 ms | 21,90 ms |
| Mémoire résidente au repos | 93,69 Mio | 16,18 Mio |
| Mémoire privée au repos | 91,55 Mio | 2,58 Mio |
| Temps CPU sur cinq secondes | 0,00 ms | 0,00 ms |
| Réouverture de 1 000 textes | 2,74 ms | 2,13 ms |
| Même liste après modification | 10,22 ms | 10,85 ms |
| Réouverture avec icônes de sources absentes | 2,67 ms | 2,25 ms |
| Même liste après modification | 7,29 ms | 12,17 ms |
| Réouverture avec 25 % d’images | 4,33 ms | 1,69 ms |
| Même liste après modification | 7,25 ms | 10,10 ms |

Rust rouvre plus vite la vue inchangée dans les trois essais. WPF redessine plus vite la liste après modification sur cette campagne. La mémoire et le CPU ont été relevés en arrière-plan avec 200 entrées et la capture suspendue. La méthode et le nombre de mesures sont détaillés ci-dessous.

## Campagne précédente · Rust 3.0.1

Mesure locale du 19 décembre 2026 avec Windows x64 build 26300, processeur AMD famille 23 modèle 113. Comparaison de la référence C# 2.9.1 en Release sous .NET Framework 4.8.1 et de Rust 3.0.1 en Release avec rustc stable 1.100.1 MSVC x64 et ThinLTO. Tous les profils de mesure sont temporaires. Les deux programmes ont été exécutés successivement sur le même poste.

Les [relevés WPF](docs/csharp.txt), le [journal des 62 tests de bibliothèque en Release](docs/rust.txt) et les [compteurs des processus](docs/processes.json) correspondent à la campagne 3.0.1. Le test supplémentaire du client en ligne de commande et les vérifications Clippy ont réussi. La [comparaison des deux rendus](docs/scaling.md) montre le lissage des icônes et du texte à quatre échelles.

La médiane d’une réouverture inchangée de 1 000 textes est de **2,30 ms** sur la version 3.0.1 et de 5,53 ms dans la référence WPF. Lors de la précédente campagne Rust 3.0.0, la médiane était de 3,03 ms après optimisation et de [6,48 ms avant optimisation](docs/rust-before-reopen.txt). Après une modification, le dessin complet prend 13,75 ms en médiane sur les textes, contre [5,70 ms avec la version GDI précédente](docs/rust-gdi-3.0.0.txt). Cette mesure comprend la recréation de la surface de dessin après fermeture. Les résultats de chaque session peuvent varier avec la charge du système.

## Démarrage et mémoire

Le [banc de processus](examples/bench_cli.rs) lance les deux applications en arrière-plan sur un bureau masqué. Chaque version reçoit une copie du même profil chiffré de 200 entrées, avec la capture suspendue, sans icône ni raccourci global, sans mise à jour automatique. L’ordre des deux versions alterne sur cinq lancements. Les chronos incluent la création des processus mesurés.

| Indicateur | C# | Rust |
| --- | ---: | ---: |
| Attente initiale Windows, médiane | 197,65 ms | 49,43 ms |
| Première réponse à `capture` depuis le lancement, médiane | 649,44 ms | 78,97 ms |
| Commande `get 1` suivante, médiane | 110,41 ms | 28,26 ms |
| Mémoire résidente au repos | 93,72 Mio | 16,14 Mio |
| Mémoire privée au repos | 92,37 Mio | 2,58 Mio |
| Temps CPU sur 5 secondes | 0,00 ms | 0,00 ms |

Temps des cinq lancements successifs jusqu’à la première attente Windows, en ms, dans leur ordre d’exécution.

- C# avec 420,27 / 205,87 / 175,72 / 196,39 / 197,65.
- Rust avec 249,50 / 51,73 / 44,85 / 49,43 / 42,65.

La première attente Windows (`WaitForInputIdle`) peut finir avant la disponibilité du serveur. Le second temps part du même instant et inclut le lancement du client, la demande d’état de capture et le décodage de sa réponse. Le troisième isole le lancement suivant du client et la lecture d’une entrée. La série ne vide pas les caches système entre les lancements.

La mémoire et le CPU concernent seulement le processus principal au cinquième lancement, après une seconde de stabilisation puis cinq secondes d’attente. La mémoire résidente comprend des pages partagées. La mémoire privée désigne les octets engagés privés. Le temps CPU cumule noyau et utilisateur. Cette fenêtre est plus courte que le cycle de maintenance Rust de 30 secondes. Elle ne permet pas de déduire une consommation nulle en continu ou pendant une capture.

Le banc vérifie aussi le contenu Unicode, les formats Base64, la lecture par identifiant, la suppression d’une entrée, l’effacement ordinaire avec conservation de l’épingle, puis l’effacement complet confirmé sur disque.

## Sélecteur de 1 000 entrées

Le [scénario Rust](src/ui/bench.rs) reprend [LargeHistoryChecks](../Checks/LargeHistoryChecks.cs). Chaque titre de texte contient un numéro suivi de 400 caractères. Les trois jeux couvrent le texte seul, les icônes de sources manquantes et une image large de 1 600 × 800 pixels toutes les quatre entrées. L’aperçu automatique est désactivé.

| Contenu | Après modification C# | Après modification Rust | Réouverture C# | Réouverture Rust |
| --- | ---: | ---: | ---: | ---: |
| Texte | 14,55 ms | 13,75 ms | 5,53 ms | 2,30 ms |
| Icônes de sources absentes | 19,14 ms | 12,47 ms | 3,92 ms | 2,51 ms |
| 25 % d’images larges | 11,66 ms | 12,26 ms | 5,20 ms | 2,02 ms |

Les temps d’ouverture sont les médianes de cinq ouvertures après changement de l’ordre des entrées et de onze réouvertures sans changement. La modification et son écriture chiffrée précèdent le chronométrage. La fenêtre est créée et chauffée au préalable.

La vue initiale, son ordre et sa sélection sont réutilisables pendant cinq secondes après fermeture pour une surface d’au plus 1 048 576 pixels. Direct2D libère sa surface de travail à la fermeture. Une vue filtrée ou déplacée dans la liste, un aperçu, une modification, le mode présentation ou une échéance expirée imposent un nouveau dessin. La mesure de mémoire au repos concerne un processus en arrière-plan, sans surface de sélecteur.

Défilement en millisecondes par déplacement, avec les deux versions côte à côte.

| Contenu | Scénario | Médiane C# | Médiane Rust | p95 C# | p95 Rust | Max C# | Max Rust |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| Texte | Après ouverture | 8,11 | 3,64 | 20,69 | 4,32 | 27,92 | 11,10 |
| Texte | Pendant le filtrage | 9,42 | 4,75 | 25,83 | 5,66 | 44,75 | 6,23 |
| Texte | Filtre effacé | 4,98 | 3,75 | 8,49 | 4,56 | 18,51 | 5,26 |
| Icônes de sources absentes | Après ouverture | 4,89 | 3,76 | 9,59 | 4,45 | 12,94 | 11,59 |
| Icônes de sources absentes | Pendant le filtrage | 6,05 | 4,76 | 12,56 | 5,59 | 33,59 | 6,10 |
| Icônes de sources absentes | Filtre effacé | 5,17 | 3,75 | 10,87 | 4,48 | 21,42 | 5,12 |
| 25 % d’images larges | Après ouverture | 6,21 | 3,95 | 9,66 | 6,23 | 363,02 | 11,00 |
| 25 % d’images larges | Pendant le filtrage | 5,75 | 4,84 | 12,39 | 5,72 | 16,63 | 6,67 |
| 25 % d’images larges | Filtre effacé | 6,88 | 3,86 | 11,83 | 4,78 | 25,77 | 5,60 |

Chaque étape déplace la vue d’environ trois lignes. Le test réalise 100 déplacements après ouverture, 200 avec le filtre « Entry » et 200 après effacement du filtre. Le p95 est le 95ᵉ centile. La recherche d’une entrée unique en fin de liste sert de contrôle fonctionnel.

WPF attend la mise en page et le retour du dispatcher à `ContextIdle`. Rust dessine les lignes visibles avec Direct2D et DirectWrite, traite les messages en attente puis appelle `GdiFlush`. Ces mesures ne couvrent pas la latence physique de l’écran. Rust exploite les miniatures de l’index sans décoder les originaux dans le test de liste. La référence dispose aussi des fichiers image complets et peut agrandir ses vignettes. Pour les sources anciennes sans chemin, Rust peut retrouver un processus actif par son nom. Les échecs sont mémorisés pendant une minute. Le test distinct de réouverture vérifie le chargement différé d’un original à partir d’un profil chiffré.

## Stockage local chiffré

Le [test Rust](src/storage/tests.rs) et le [banc C#](src/storage/benchmark.ps1) utilisent successivement le même profil DPAPI de 1 000 textes et restaurent l’index initial entre les séries. Chaque opération comporte trois passages de chauffe et 31 mesures. La préparation des fichiers et le démarrage de PowerShell sont exclus.

L’index chiffré mesurait 774 342 octets. Les temps sont exprimés en millisecondes.

| Opération | Médiane C# | Médiane Rust | p95 C# | p95 Rust |
| --- | ---: | ---: | ---: | ---: |
| Ouvrir le profil | 60,530 | 54,659 | 76,816 | 58,339 |
| Lire une entrée | 0,298 | 0,342 | 0,351 | 0,390 |
| Recopier une entrée existante | 76,595 | 63,655 | 91,797 | 69,452 |

Ouvrir inclut la désérialisation de l’index et, en Rust, le verrou de session. Lire déchiffre un contenu. Recopier une entrée existante incrémente son compteur puis persiste l’index. Rust vérifie aussi la lisibilité et les empreintes des doublons de ce scénario. Ce dernier traitement reste synchrone. Il peut retarder l’interface lorsque l’historique est volumineux.

## Reproduire les essais

Depuis la racine du dépôt, avec les exécutables C# et leurs tests déjà compilés en Release selon le [guide de compilation](../docs/BUILDING.md), lancez la commande suivante avec PowerShell 7. Les tests de fenêtres demandent un compte pouvant créer un bureau privé. Les essais croisés demandent Windows PowerShell 5.1. La reconnaissance de caractères utilise un pack OCR Windows.

```powershell
.\rust\compare.ps1
```

Le [script de comparaison](compare.ps1) compile Rust avant la première mesure. Il écrit les résultats bruts dans `rust/target/comparison/`. L’option `-SkipBuild` suppose que les deux exécutables Rust, le banc `bench_cli` et les tests Release sont déjà compilés.

## Essais complémentaires

Les [tests de collage](tests/office/README.md) sont indépendants du chronométrage. Le [journal de la version 3.0.0](docs/paste-tests.txt) couvre EDIT, RichEdit, Word et Excel. La campagne de rendu 3.0.1 utilise des bureaux masqués. Elle ne relance pas les tests interactifs avec le presse-papiers de la session. La [comparaison visuelle](docs/visual.md) détaille les différences entre les deux interfaces.
