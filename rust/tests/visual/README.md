# Comparer les captures WPF et Win32

Cet outil de test lit les PNG de `rust/target` et écrit un tableau Markdown sur la sortie standard. Il reste séparé des exécutables Rust distribués. Les commandes PowerShell suivantes partent du dossier `rust/`.

## Utiliser les captures existantes

La compilation demande le SDK .NET, le kit de développement .NET Framework 4.8.1 et le binaire C# de référence. Si `../Maccy/bin/Release/net481/Maccy.exe` manque, compilez-le avec `dotnet build ../Maccy/Maccy.csproj -c Release`.

```powershell
dotnet build .\tests\visual\Visual.csproj -c Release
$visual = '.\tests\visual\bin\Release\net481\Maccy.Checks.exe'
& $visual --compare
```

Le mode `--compare` lit les fichiers sans ouvrir de bureau, modifier les images ni accéder à un profil. Le code de sortie vaut 0 si les deux paires obligatoires ont des dimensions identiques, 2 si une capture obligatoire manque ou si les dimensions diffèrent, et 1 en cas d’erreur de lecture. Les écarts de couleur sont informatifs.

## Régénérer les captures

Sous Windows, les scénarios utilisent des bureaux privés jamais activés et des historiques temporaires. La création de bureau doit être permise. Le test WPF utilise directement les fenêtres de référence en évitant les services du contrôleur, notamment le presse-papiers et les mises à jour. Les tests Rust requièrent [la chaîne de compilation du projet](../../README.md).

```powershell
& $visual
. .\dev.ps1
cargo test --locked --release --lib ui::bench::synthetic_picker -- --ignored --exact
cargo test --locked --release --lib ui::bench::picker_antialiasing -- --ignored --exact --nocapture
cargo test --locked --release --lib ui::dialogs::visuals::dialog_screenshots -- --ignored --exact
& $visual --compare
```

Le premier test Rust mesure aussi les performances sur un historique de 1 000 entrées. Le deuxième vérifie le lissage aux échelles Windows simulées de 100, 125, 150 et 200 %, en thèmes clair et sombre. Le troisième fournit les captures des préférences.

## Interpréter le rapport

Le scénario principal compare `picker-light.png` et `picker-preview.png` à leurs homologues préfixés par `wpf-`. Les deux applications affichent sept entrées fictives en français, avec la première épinglée sur H. Les rapports comptent chaque pixel dont au moins un canal rouge, vert, bleu ou alpha diffère, puis ceux dont l’écart dépasse strictement 16 sur 255. L’erreur moyenne absolue porte sur tous les canaux RVB de tous les pixels. L’horodatage, le clignotement du curseur, le DPI et le lissage des polices peuvent varier. Aucune zone n’est masquée.

Les fenêtres sont comparées à leur taille native, sans recadrage ni redimensionnement. Les six pages de préférences utilisent le même profil synthétique de sept éléments et la même limite de 1 000 entrées. Si les tailles, les thèmes ou les langues sont incompatibles, seules les dimensions sont indiquées. Le rapport complète l’inspection visuelle des captures et les tests des commandes.
