# Défilement avec le volet F2 · Rust 3.0.3

## Pourquoi les images ralentissaient la liste

Dans la référence C#, [le changement de sélection](../../Maccy/Picker.xaml.cs) déclenche [la lecture et la préparation de l’image](../../Maccy/Controller.cs) sur le thread de la fenêtre. La version Rust 3.0.2 faisait de même. À chaque nouvelle sélection, le programme devait lire et déchiffrer le contenu, décoder l’image et calculer un aperçu réduit avant de rendre la main à Windows. Un coup de molette pouvait aussi redessiner et redimensionner l’image même lorsque la sélection restait identique.

La version 3.0.3 affiche immédiatement la miniature de l’index lorsqu’elle existe. Elle charge le détail sur un thread unique et ignore les résultats dépassés. Pour un survol, elle attend 42 ms de stabilité avant de lancer un nouveau décodage. Une ouverture explicite par F2 déclenche le chargement dès le départ. Le [cache temporaire](../src/ui/preview.rs) garde au maximum quatre aperçus réduits dans 8 Mio. Il est vidé à la fermeture du volet ou de la fenêtre. Aucun nouveau fichier ni réglage n’est nécessaire.

## Méthode de mesure

Le [scénario reproductible](../src/ui/bench/motion.rs) crée une fenêtre Win32 de 850 × 550 unités logiques à 96 DPI sur un bureau privé avec un profil temporaire chiffré. Le profil contient 28 textes et quatre PNG synthétiques distincts de 2 560 × 1 440 pixels. Le test ouvre F2, attend l’aperçu détaillé, puis applique 40 crans de molette alternés, avec la même image dans le volet. Il survole ensuite 40 lignes en alternant une image et un texte. Les 8 premières lignes sont parcourues cinq fois. Le dernier survol revient à l’image initiale, déjà en cache sur la version 3.0.3.

La durée par événement comprend le traitement de l’entrée, le dessin, la vidange de la file de messages et la synchronisation GDI. Elle exclut le délai physique de l’écran. La durée jusqu’au détail inclut le décodage et le dernier rendu. Les chronos du survol ne mesurent donc pas le décodage complet pour chaque ligne traversée.

## Résultats

[Journal avant](f2-before.txt) · [Journal après](f2-after.txt) · [Suite Release](rust-3.0.3.txt)

Les deux exécutables de test Release ont été mesurés après compilation, sans autre compilation en parallèle. Trois passages par version ont été exécutés successivement en inversant l’ordre du deuxième couple. Chaque colonne donne la médiane des trois mesures du même indicateur. Le 95e centile est celui de chaque passage avant agrégation.

| Temps de réponse | Médiane 3.0.2 | Médiane 3.0.3 | 95e centile 3.0.2 | 95e centile 3.0.3 |
| --- | ---: | ---: | ---: | ---: |
| Molette avec image fixe | 7,77 ms | 3,65 ms | 9,49 ms | 4,59 ms |
| Survol d’un texte | 16,39 ms | 7,58 ms | 18,16 ms | 9,37 ms |
| Survol d’une image | 71,77 ms | 8,19 ms | 80,72 ms | 10,53 ms |

À l’ouverture de F2 sur une image, le premier rendu passe de 84,98 à 11,22 ms. Le détail est disponible après 73,10 ms en médiane sur la 3.0.3.

En fin de test, la 3.0.3 ferme le volet, le rouvre sur un texte puis sélectionne une image absente du cache. La vignette apparaît en **7,37 ms** et l’image détaillée en **116,35 ms** depuis le changement de sélection. Cette durée inclut la temporisation de 42 ms. Le détail peut arriver plus tard qu’avec le chargement bloquant de la 3.0.2. Entre-temps la liste accepte les autres entrées.

Ces mesures concernent les deux versions Rust sur le même poste Windows x64. La version C# a été examinée pour comprendre le comportement commun. Les durées changent selon les images, la résolution, le stockage et la charge du système. La comparaison ne couvre pas tous les écrans et formats.

## Contrôles de régression

- Un résultat retardé ne peut remplacer la nouvelle sélection, une entrée modifiée ou le contenu d’un volet rouvert.
- Quand le texte OCR est affiché avant la fin du décodage, le résultat de l’image laisse cet onglet actif.
- Les passages en mode présentation et la fermeture du sélecteur révoquent les résultats en cours.
- Le test compare les pixels du volet de droite avant et après le défilement et vérifie que la partie gauche a changé.
- Les tests du cache contrôlent la limite en octets, le nombre maximal d’images et la libération des entrées. Le collage continue à utiliser les données originales de l’historique.

Pour reproduire les essais depuis `rust/` avec un bureau privé autorisé, sans accès au contenu du presse-papiers de la session, exécutez les commandes suivantes.

```powershell
. ./dev.ps1
cargo test --release --locked --lib ui::bench::motion -- --ignored --nocapture --test-threads=1
```
