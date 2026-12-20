# Comparaison des captures WPF et Win32

| Écran | WPF (px) | Rust (px) | Pixels différents | Écart > 16 | Erreur moyenne RVB |
|---|---:|---:|---:|---:|---:|
| Historique | 450×394 | 450×394 | 9222 (5,20 %) | 6262 (3,53 %) | 2,219 |
| Aperçu | 850×394 | 850×394 | 15023 (4,49 %) | 10734 (3,21 %) | 2,279 |
| Général | 600×536 | 600×536 | 66110 (20,56 %) | 29236 (9,09 %) | 9,709 |
| Confidentialité | 600×536 | 600×536 | 39345 (12,23 %) | 29984 (9,32 %) | 10,883 |
| Raccourcis | 600×536 | 600×536 | 34459 (10,71 %) | 28023 (8,71 %) | 10,210 |
| Affichage | 600×536 | 600×536 | 72790 (22,63 %) | 27912 (8,68 %) | 8,776 |
| Mises à jour | 600×536 | 600×536 | 17099 (5,32 %) | 12651 (3,93 %) | 4,481 |
| Épingles | 600×536 | 600×536 | 28176 (8,76 %) | 22703 (7,06 %) | 8,386 |

Un pixel dépasse la tolérance si au moins un canal RVBA varie de plus de 16 sur 255. L’erreur moyenne est la moyenne des écarts absolus sur les trois canaux de couleur, sur une échelle de 0 à 255.
Aucune mise à l’échelle. Le tiret indique des dimensions différentes ou une capture absente. L’astérisque indique une autre langue, un autre thème ou un contenu différent. Seules les dimensions sont alors comparées.
L’horodatage, le curseur de saisie et le lissage des polices peuvent faire varier ces mesures.

[Comparer le lissage avant et après correction](scaling.md) à 100, 125, 150 et 200 %.

## Captures à taille réelle

### Historique

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Historique C#](wpf-picker-light.png) | ![Historique Rust](picker-light.png) |

### Aperçu

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Aperçu C#](wpf-picker-preview.png) | ![Aperçu Rust](picker-preview.png) |

### Général

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Général C#](wpf-settings-general.png) | ![Général Rust](preferences-light.png) |

### Confidentialité

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Confidentialité C#](wpf-settings-privacy.png) | ![Confidentialité Rust](preferences-privacy.png) |

### Raccourcis

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Raccourcis C#](wpf-settings-shortcuts.png) | ![Raccourcis Rust](preferences-shortcuts.png) |

### Affichage

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Affichage C#](wpf-settings-appearance.png) | ![Affichage Rust](preferences-appearance.png) |

### Mises à jour

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Mises à jour C#](wpf-settings-updates.png) | ![Mises à jour Rust](preferences-updates.png) |

### Épingles

| C# · WPF | Rust · Win32 |
| --- | --- |
| ![Épingles C#](wpf-settings-pins.png) | ![Épingles Rust](preferences-light-pins.png) |

## Autres écrans Rust

- [Historique sombre](picker-dark.png)
- [Aperçu sombre](picker-preview-dark.png)
- [Présentation et pile](picker-private.png)
- [Collage intelligent](smart-light.png)
- [Édition d’une épingle](editor-dark.png)
- [Champs d’un modèle](template-dark.png)
- [Préférences agrandies](preferences-resized.png)
- [Préférences après défilement](preferences-scrolled.png)
- [Préférences sombres](preferences-dark.png)
- [Liste des épingles](preferences-pins.png)
- [Demande de suppression](preferences-delete.png)
- [Raccourcis en arabe](preferences-rtl.png)

Les comparaisons portent sur les surfaces clientes et incluent les textes. La rastérisation des polices avec DirectWrite ou GDI selon le contrôle, les bordures, le focus et les contrôles Windows expliquent une partie des différences. Les horodatages des deux profils reflètent leur création à des instants distincts. Aucune tolérance ne vaut validation automatique de la lisibilité ou de la parité. Les [instructions du pilote](../tests/visual/README.md) décrivent le scénario et la reproduction des captures.
