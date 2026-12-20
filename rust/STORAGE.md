# Historique chiffré et récupération

## Identifier le profil utilisé

| Édition | Racine du profil | Dossier C# | Dossier Rust |
| --- | --- | --- | --- |
| Portable | `%LOCALAPPDATA%\Maccy` | `History` | `History-Rust` |
| Microsoft Store | Dossier local du paquet renvoyé par Windows, généralement `%LOCALAPPDATA%\Packages\<famille>\LocalState` | `History` | `History-Rust` |

Un MSIX avec l’identité de test possède sa propre racine. Il ne voit pas le profil de l’application publiée. Les éditions portable et Store ne fusionnent jamais leurs données.

**Exception pour les profils personnalisés.** Si la variable d’environnement `MACCY_HISTORY_DIRECTORY` contient un chemin, les deux programmes utilisent directement ce dossier. Le lancement de Rust sur ce chemin peut donc modifier l’historique C# existant. Pour les essais, utilisez exclusivement une copie dans un autre dossier ou un profil vide. Les deux programmes honorent le même verrou exclusif de profil, `session.lock`.

## Déroulement du premier lancement

1. Quittez la version précédente et conservez assez d’espace disque pour une seconde copie de l’historique. Une sauvegarde complète est recommandée avant une mise à niveau.
2. Lorsque History-Rust est absent et que History contient un index, Rust prend le verrou du profil source, déchiffre l’index en mémoire et vérifie son format. Il recopie uniquement les fichiers chiffrés référencés, puis l’index chiffré, dans un répertoire provisoire du même dossier parent.
3. Rust publie la copie par renommage du répertoire. Il ouvre ensuite le nouveau profil sous verrou. Les règles d’expiration enregistrées prennent effet dès l’ouverture. Une épingle reste exemptée d’expiration.
4. Les lancements suivants réutilisent History-Rust. Même un dossier History-Rust vide empêche une nouvelle importation. Si le profil Rust est effacé intégralement, le prochain lancement peut réimporter les données encore présentes dans History.

Après l’import, les deux dossiers sont indépendants. Une modification, une suppression, un effacement à la fermeture ou une expiration dans Rust ne se répercute pas dans le profil C#, dans une sauvegarde ou dans l’historique du presse-papiers Windows. Interrompre le programme pendant l’import peut laisser un répertoire chiffré Maccy-import-… à côté des deux profils.

## En cas d’erreur

**Conservez chaque dossier complet.** Fermez les deux versions avant toute copie. Rangez les sauvegardes dans un emplacement privé. Une sauvegarde exploitable associe history-v1.dat à tous les fichiers .clip du même instant. Une entrée modifiée peut désigner un fichier dont l’identifiant diffère du sien. Évitez de mélanger plusieurs instantanés ou d’écraser le seul exemplaire disponible.

| Situation | Marche à suivre |
| --- | --- |
| Profil occupé | Vérifiez la zone de notification et les autres sessions du compte. Quittez le programme actif puis relancez-le. Le verrou est un descripteur Windows. Supprimer le fichier session.lock ne libère pas un verrou actif. |
| Import interrompu ou espace insuffisant | Sauvegardez les dossiers, vérifiez l’espace disponible et la présence de l’index et de tous ses fichiers dans History. Si History-Rust est absent, relancez Rust pour reprendre l’import depuis le début. |
| Échec de déchiffrement | Retrouvez la session Windows d’origine et ses clés DPAPI. Copier les fichiers seuls vers un autre compte ou une autre machine ne garantit pas leur lecture. |
| Index absent avec des fichiers .clip, index incomplet ou version inconnue | Rust refuse d’initialiser un historique vide sur des données ambiguës. Conservez l’original, essayez une copie d’une sauvegarde complète et utilisez la version qui a écrit le profil si elle est plus récente. |
| Un contenu isolé ne s’ouvre pas | L’import vérifie l’index et la copie des fichiers. Les contenus sont déchiffrés à la demande. Vérifiez la même entrée dans une copie antérieure du profil. |
| Aucune capture après la mise à niveau | Vérifiez la pause et les listes d’exclusion. Les références arrière et les assertions avant et arrière courantes sont prises en charge. Des règles .NET particulières, comme les groupes d’équilibrage, peuvent être incompatibles. Une règle invalide bloque la capture par précaution. Adaptez les règles dans les préférences avant de reprendre les copies. |

Pour revenir à C#, fermez Rust et relancez l’ancienne édition sans chemin personnalisé. Elle retrouve son propre instantané. Pour réessayer un import complet, sauvegardez et renommez le dossier History-Rust existant quand les deux programmes sont fermés, puis lancez Rust. Les éléments ajoutés uniquement dans le profil renommé resteront dans ce dossier. Il n’existe pas de fusion automatique.

Pour restaurer une sauvegarde Rust, placez une **copie** de son contenu dans un nouveau History-Rust, en laissant les originaux de côté. Utilisez le compte Windows d’origine. Vérifiez les réglages de durée de conservation et d’effacement à la fermeture sur la copie avant de la considérer comme définitive. Si la zone de notification et le raccourci ont été désactivés simultanément, relancez Maccy.exe sans argument pour demander l’ouverture du sélecteur.

## Format et garanties techniques

- L’index history-v1.dat regroupe les réglages, l’ordre des entrées, les titres, les empreintes des formats, les métadonnées, les miniatures et les résultats OCR. Les fichiers nommés par un GUID sans tirets et le suffixe .clip contiennent les données originales. Chaque fichier est protégé séparément par DPAPI dans le contexte de l’utilisateur Windows.
- [Le lecteur binaire](src/storage/nbfx.rs) implémente le sous-ensemble du XML binaire .NET produit par le sérialiseur C#. [Le contrat](src/storage/contract.rs) conserve l’ordre des membres, les formats étendus JPEG, TIFF et GIF, les formats natifs et les valeurs nulles significatives. Une épingle sans raccourci et une entrée non épinglée restent distinctes. Les anciennes durées de 1, 24 et 168 heures deviennent respectivement une heure, un jour et une semaine.
- Les fichiers chiffrés sont limités à 160 Mio chacun à la lecture et à l’écriture. Cette borne laisse de la place aux en-têtes et métadonnées autour des 128 Mio de contenu admis par capture. Un index de taille exceptionnelle peut donc être refusé. Un échec de lecture de l’index interrompt l’ouverture.
- [Les transactions](src/storage.rs) réutilisent les entrées inchangées. Une nouvelle copie ou une modification de texte écrit un nouveau fichier, puis [la couche Windows](src/storage/files.rs) synchronise et remplace l’index par renommage dans le même dossier. En cas d’échec avant ce remplacement, l’index précédent reste utilisable. Les anciens contenus sont retirés après publication. Si un fichier supprimé est encore verrouillé, Rust réessaie pendant la session. Une interruption brutale peut laisser des fichiers chiffrés non référencés. Rust préserve les fichiers inconnus trouvés dans le dossier.
- Lors d’une nouvelle copie, un doublon n’est réutilisé qu’après vérification du contenu chiffré et de ses empreintes. Pour les fichiers d’au moins 1 Mio, le résultat est réutilisé tant que taille, date de création et dernière écriture concordent. Un contenu manquant ou illisible ne bloque plus l’enregistrement d’une nouvelle copie. Les limites habituelles d’historique et d’expiration continuent de s’appliquer aux éléments non épinglés.
- Les [règles d’exclusion](src/patterns.rs) sont limitées à 16 Kio par expression et 64 Kio pour la liste. Une liste peut comporter 32 règles nécessitant le moteur avancé. Dans ce cas, un texte dépassant 64 Kio en UTF-8 ou une vérification dépassant son budget est ignoré en entier, sans se limiter au début du texte.
- Les transferts demandés par l’utilisateur, notamment un texte sous forme de fichier ou un glisser-déposer PNG, nécessitent des fichiers temporaires **non chiffrés**. [Le nettoyage](src/storage/transfers.rs) cible les noms réservés dans le sous-dossier temporaire propre au profil après deux minutes, à la fermeture normale et pour les fichiers expirés au prochain démarrage.

## Vérification de la compatibilité

Les tests utilisent des répertoires temporaires neufs. Depuis le dossier rust, avec la version de référence déjà compilée dans Maccy/bin/Release/net481 et Windows PowerShell 5.1 disponible, exécutez la commande suivante.

~~~powershell
cargo test --locked --release --lib storage::tests -- --include-ignored --nocapture --test-threads=1
~~~

Le [test croisé](src/storage/interop.ps1) crée un profil avec l’assemblage C#, l’importe dans Rust puis fait relire les changements par ce même assemblage. Les exemples couvrent notamment Unicode, un texte long, une épingle modèle, une image GIF avec OCR, un format natif, une préférence de confidentialité et un remplacement de contenu. Ces outils de test ne font pas partie des exécutables livrés.

Le [banc de stockage](src/storage/benchmark.ps1) utilise les mêmes 1 000 textes synthétiques et restaure le même index initial entre les deux séries. L’ouverture mesure la création du gestionnaire d’historique en mémoire. La lecture charge une entrée chiffrée. La copie répétée met à jour son compteur et persiste l’index. Chaque série comporte trois passages de chauffe et 31 mesures. Les temps de démarrage de PowerShell et la génération des données sont exclus. Les résultats se trouvent dans [PERFORMANCE.md](PERFORMANCE.md).
