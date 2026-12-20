# Lissage de l’historique dans Maccy 3.0.1

Le [test de rendu](../src/ui/bench.rs) ouvre une fenêtre Win32 de 450 × 400 unités logiques sur un bureau privé avec sept entrées fictives. Pour chaque échelle, il redessine entièrement la fenêtre dans un tampon ayant les dimensions physiques correspondantes. Ces échelles sont simulées, sans modifier la configuration des écrans du poste.

Les captures « avant » reproduisent le dessin GDI du sélecteur. Les captures « après » utilisent le [moteur Direct2D et DirectWrite](../src/ui/vector.rs). Ouvrir les liens à taille réelle permet d’examiner les contours du presse-papiers, les icônes de la barre d’outils, le texte indicatif de la recherche et le bouton Paste.

| Échelle et thème | Avant | Après |
| --- | --- | --- |
| 100 % · Clair | [GDI](gdi-picker-96-light.png) | [Direct2D](picker-96-light.png) |
| 100 % · Sombre | [GDI](gdi-picker-96-dark.png) | [Direct2D](picker-96-dark.png) |
| 125 % · Clair | [GDI](gdi-picker-120-light.png) | [Direct2D](picker-120-light.png) |
| 125 % · Sombre | [GDI](gdi-picker-120-dark.png) | [Direct2D](picker-120-dark.png) |
| 150 % · Clair | [GDI](gdi-picker-144-light.png) | [Direct2D](picker-144-light.png) |
| 150 % · Sombre | [GDI](gdi-picker-144-dark.png) | [Direct2D](picker-144-dark.png) |
| 200 % · Clair | [GDI](gdi-picker-192-light.png) | [Direct2D](picker-192-light.png) |
| 200 % · Sombre | [GDI](gdi-picker-192-dark.png) | [Direct2D](picker-192-dark.png) |

## Exemple à 100 %

| Avant | Après |
| --- | --- |
| ![Ancien sélecteur](gdi-picker-96-light.png) | ![Sélecteur 3.0.1](picker-96-light.png) |

## Contrôles

Le test échantillonne les quatre angles du bouton séparément. Il compte les pixels de transition et le nombre de nuances distinctes sur le canal offrant le plus fort contraste. Avant correction, chaque coin passe directement de la couleur du fond à celle du bouton. Le test exige au moins deux nuances dans chaque coin, seize dans le libellé Paste et vérifie aussi le contenu du pictogramme et de la recherche. Les valeurs sont dans le [journal des tests Release](rust.txt).

Les essais ne reconfigurent aucun écran et ne vérifient pas physiquement le déplacement entre deux moniteurs. Les [instructions de reproduction](../tests/visual/README.md) décrivent également la comparaison avec WPF.
