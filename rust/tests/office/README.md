# Collage de bout en bout sous Windows

Ces essais utilisent une session interactive. Fermez Word, Excel et Maccy. Choisissez un presse-papiers de test sans contenu sensible. Pendant l’essai, laissez les fenêtres au premier plan et évitez d’utiliser le clavier, la souris et le presse-papiers. La pile reçoit de vrais Ctrl+V. Windows et les autres gestionnaires peuvent conserver des copies fictives dans leurs historiques.

Les pilotes vérifient les formats qu’ils peuvent sauvegarder, conservent le contenu initial en mémoire et contrôlent les changements de propriétaire. Une copie extérieure peut empêcher la restauration afin de préserver la nouvelle copie. Vérifiez le message de restauration à la fin de chaque parcours. La fermeture forcée d’un test peut empêcher cette opération.

Depuis la racine du dépôt, avec PowerShell 7 et les [outils Rust](../../README.md), choisissez le parcours souhaité.

```powershell
# Windows EDIT et RichEdit sur bureau masqué
.\rust\test-paste.ps1 -DesktopClipboard

# Même essai, puis piles dans un champ Windows isolé des documents personnels
.\rust\test-paste.ps1 -DesktopClipboard -Stacks

# Tous les essais de collage, y compris Word et Excel
.\rust\test-paste.ps1 -DesktopClipboard -Stacks -Office
```

L’option `-SkipBuild` réemploie les exécutables Release. Les parcours `-Stacks` et `-Office` exigent la référence dans `Maccy/bin/Release/net481`, le SDK .NET et le kit .NET Framework 4.8.1 pour compiler le pilote. Seul `-Office` exige Word, Excel et un pack OCR anglais. Le pilote utilise le contrat C# pour préparer et relire le profil. Le sélecteur, la capture, la CLI et les collages testés proviennent des exécutables Rust. Aucun pilote de test n’est distribué.

| Cible | Contrôles |
| --- | --- |
| [Win32 et RichEdit](../../examples/native/e2e.rs) | Notification réelle, historique temporaire chiffré, lecture par la CLI, insertion dans EDIT et RichEdit via WM_PASTE, mise en forme riche et suppression de la mise en forme |
| [Piles](Stacks.cs) | Deux profils avec et sans collage automatique. Ctrl+Espace et Entrée ou messages de Ctrl+clic et bouton. Vérification des quatre numéros par MSAA, Ctrl+V successifs ou en rafale, contenu exact reçu dans EDIT, compteur de chaque entrée et annulation par réouverture |
| [Word et Excel](RustOffice.cs) | Ouverture par Ctrl+Alt+F11, recherche, texte Word vers Excel, pile de deux éléments, Excel vers Word, épingle avec raccourci personnalisé, restauration riche depuis la CLI, édition de texte et d’épingle, recherche OCR et image collée dans Word |

Les documents Office sont créés pour le test puis fermés sans sauvegarde. Les fenêtres du premier parcours utilisent un bureau privé dans la station interactive. Pour une station intégralement privée, la commande `cargo run --locked --release --example native` depuis `rust/` demande les droits de création d’une station Windows et s’arrête si Windows les refuse. Elle ne bascule jamais automatiquement sur le presse-papiers de la session.

## Dernière campagne

Le [journal Release 3.0.2](../../docs/paste-tests.txt) confirme la restauration du presse-papiers Windows après Win32, après chacun des deux profils de piles et après Office. Le script exige les deux confirmations pour les piles et celle du parcours Office. Le pilote vérifie l’identité d’un nouveau serveur Excel et l’absence de classeur avant de créer le sien. Un processus d’automatisation Excel sans fenêtre peut rester actif après la fermeture normale. Le script ne termine pas de force les applications Office.

Le parcours en rafale envoie toutes les pressions sur V dans un seul appel Windows avec Ctrl maintenu. Il attend les quatre libellés de sélection avant le clic sur le bouton. Windows peut traiter un message de souris envoyé par le pilote avant les événements clavier qui le précèdent. Une fois la pile active, le test n’attend jamais que le presse-papiers contienne l’élément suivant pour envoyer le prochain Ctrl+V.

Deux entrées synthétiques avaient le même titre avant l’essai de modification. Les applications Office peuvent republier du texte avec des formats différents. Le test relève l’identifiant sélectionné, vérifie que la modification conserve cet identifiant et compare ensuite le texte reçu dans Excel.
