using System;
using System.Collections.Generic;
using System.IO;
using System.Text.RegularExpressions;
using System.Globalization;
using System.Linq;
using System.Windows;
using System.Windows.Controls;

namespace Maccy.Windows;

internal static class L
{
    internal static string Language { get; set; }
    private static readonly Dictionary<string, string> French = new()
    {
        ["Edit item…"] = "Modifier l’élément…",
        ["Edit item"] = "Modifier l’élément",
        ["Copy recognized text"] = "Copier le texte reconnu",
        ["Pin"] = "Épingler",
        ["Unpin"] = "Désépingler",
        ["Application"] = "Application",
        ["Dimensions"] = "Dimensions",
        ["Image size"] = "Taille de l’image",
        ["{0:N0} bytes"] = "{0:N0} octets",
        ["Number of copies"] = "Nombre de copies",
        ["{0}, {1} of {2}"] = "{0}, {1} sur {2}",
        ["This item is no longer editable."] = "Cet élément n’est plus modifiable.",
        ["Saving edited content converts this item to plain text."] = "Enregistrer ce contenu le convertira en texte brut.",
        ["Notify when a copy is captured"] = "Notifier lors de l’enregistrement d’une copie",
        ["Notify when an item is copied from history"] = "Notifier lors d’une copie depuis l’historique",
        ["Play a sound on capture and selection"] = "Jouer un son lors de la capture et de la sélection",
        ["Added to clipboard history"] = "Ajouté à l’historique du presse-papiers",
        ["Copied from history"] = "Copié depuis l’historique",
        ["Manage startup in Windows"] = "Gérer le démarrage dans Windows",
        ["Windows notification settings"] = "Paramètres de notification de Windows",
        ["Open Microsoft Store updates"] = "Ouvrir les mises à jour du Microsoft Store",
        ["History on disk: {0:N1} MiB"] = "Historique sur le disque : {0:N1} Mio",
        ["Maximum history image height (1–200)"] = "Hauteur maximale des images dans l’historique (1–200)",
        ["Preview pane width"] = "Largeur du volet d’aperçu",
        ["Highlight search matches"] = "Mise en évidence des résultats",
        ["Bold"] = "Gras",
        ["Italic"] = "Italique",
        ["Underline"] = "Souligné",
        ["Color"] = "Couleur",
        ["Show search field"] = "Afficher le champ de recherche",
        ["Always"] = "Toujours",
        ["During search"] = "Pendant la recherche",
        ["Hidden"] = "Masqué",
        ["Show whitespace symbols"] = "Afficher les symboles d’espacement",
        ["Show title"] = "Afficher le titre",
        ["Show item type icons"] = "Afficher les icônes de type d’entrée",
        ["Show source application icons"] = "Afficher les icônes des applications sources",
        ["Show hex color swatches"] = "Afficher les échantillons de couleurs hexadécimales",
        ["Show footer"] = "Afficher le pied de fenêtre",
        ["Show notification area icon"] = "Afficher l’icône dans la zone de notification",
        ["Notification area icon"] = "Icône de la zone de notification",
        ["Clipboard"] = "Presse-papiers",
        ["Scissors"] = "Ciseaux",
        ["Paperclip"] = "Trombone",
        ["Show recent copy in the icon tooltip"] = "Afficher la dernière copie dans l’infobulle de l’icône",
        ["Ask before clearing history"] = "Demander confirmation avant d’effacer l’historique",
        ["Reset saved popup position"] = "Réinitialiser la position de la fenêtre",
        ["Add application…"] = "Ajouter une application…",
        ["Applications (*.exe)|*.exe"] = "Applications (*.exe)|*.exe",
        ["Reset format exclusions"] = "Réinitialiser les formats exclus",
        ["Choose an image height between 1 and 200."] = "Choisissez une hauteur d’image entre 1 et 200.",
        ["Choose a preview width of at least 200."] = "Choisissez une largeur d’aperçu d’au moins 200.",
        ["Privacy policy (English)"] = "Politique de confidentialité (en anglais)",
        ["Microsoft Store manages updates for this installation."] = "Le Microsoft Store gère les mises à jour de cette installation.",
        ["Interface language"] = "Langue de l’interface",
        ["Unpinned history limit"] = "Nombre maximal d’éléments non épinglés",
        ["Sort history by"] = "Trier l’historique par",
        ["Search mode"] = "Mode de recherche",
        ["Paste automatically on selection"] = "Coller automatiquement à la sélection",
        ["Remove formatting by default"] = "Coller en texte brut par défaut",
        ["Show pinned items at the bottom"] = "Afficher les épingles en bas",
        ["Start Maccy when I sign in"] = "Lancer Maccy à l’ouverture de session",
        ["General"] = "Général",
        ["Capture text (including HTML and RTF)"] = "Enregistrer le texte (y compris HTML et RTF)",
        ["Capture images"] = "Enregistrer les images",
        ["Capture files"] = "Enregistrer les fichiers",
        ["Capture only from the listed apps"] = "Enregistrer uniquement les copies des applications listées",
        ["Applications (process names separated by commas)"] = "Applications (noms des processus séparés par des virgules)",
        ["Exclude matching text (one regular expression per line)"] = "Exclure les textes correspondants (une expression régulière par ligne)",
        ["Ignore clipboard formats (one name or numeric ID per line)"] = "Ignorer des formats du presse-papiers (un nom ou identifiant par ligne)",
        ["Clear unpinned history on exit"] = "Effacer l’historique non épinglé à la fermeture",
        ["Also empty the Windows clipboard when clearing history"] = "Vider aussi le presse-papiers Windows à l’effacement de l’historique",
        ["Privacy"] = "Confidentialité",
        ["Open history"] = "Ouvrir l’historique",
        ["Pin / unpin"] = "Épingler / désépingler",
        ["Delete item"] = "Supprimer l’élément",
        ["Preview"] = "Aperçu",
        ["Focus a field and press the new shortcut. Backspace clears it."] = "Sélectionnez un champ et appuyez sur le nouveau raccourci. Retour arrière l’efface.",
        ["Shortcuts"] = "Raccourcis",
        ["Open history at"] = "Position de l’historique",
        ["Display"] = "Écran",
        ["Open preview automatically"] = "Ouvrir l’aperçu automatiquement",
        ["Preview delay (milliseconds)"] = "Délai de l’aperçu (millisecondes)",
        ["Appearance"] = "Affichage",
        ["History theme"] = "Thème de l’historique",
        ["System"] = "Système",
        ["Light"] = "Clair",
        ["Dark"] = "Sombre",
        ["Sage"] = "Sauge",
        ["Plum"] = "Prune",
        ["Clear search"] = "Effacer la recherche",
        ["Windows release repository (owner/name)"] = "Dépôt des versions Windows (propriétaire/nom)",
        ["Check for updates at startup and daily"] = "Rechercher les mises à jour au démarrage puis tous les jours",
        ["Check for updates"] = "Rechercher les mises à jour",
        ["View release"] = "Voir la version",
        ["Updates"] = "Mises à jour",
        ["System language"] = "Langue du système",
        ["Maccy preferences"] = "Préférences de Maccy",
        ["Edit pin · Maccy"] = "Modifier l’épingle · Maccy",
        ["Save"] = "Enregistrer",
        ["Cancel"] = "Annuler",
        ["_Alias"] = "_Alias",
        ["Shortcut (_Ctrl+)"] = "Raccourci (_Ctrl+)",
        ["_Content"] = "_Contenu",
        ["Last copied"] = "Dernière copie",
        ["First copied"] = "Première copie",
        ["Most copied"] = "Nombre de copies",
        ["Exact"] = "Exacte",
        ["Fuzzy"] = "Approximative",
        ["Regex"] = "Expression régulière",
        ["Mixed"] = "Mixte",
        ["Pointer"] = "Pointeur",
        ["Screen center"] = "Centre de l’écran",
        ["Active window"] = "Centre de la fenêtre active",
        ["Notification area"] = "Zone de notification",
        ["Last position"] = "Dernière position",
        ["Automatic"] = "Automatique",
        ["History menu"] = "Menu de l’historique",
        ["Clipboard history"] = "Historique du presse-papiers",
        ["Search clipboard history"] = "Rechercher dans l’historique",
        ["No matching items"] = "Aucun résultat",
        ["Clipboard capture is paused"] = "L’enregistrement est en pause",
        ["Copy something to start your history"] = "Copiez un élément pour commencer",
        ["Paused · "] = "En pause · ",
        [" item"] = " élément",
        [" items"] = " éléments",
        ["Paste  ↵"] = "Coller  ↵",
        ["Copy  ↵"] = "Copier  ↵",
        ["Start stack  ↵"] = "Démarrer la pile  ↵",
        ["{0} marked · Ctrl+Space to toggle"] = "{0} sélectionné(s) · Ctrl+Espace pour modifier",
        ["Stack {0}"] = "Pile {0}",
        [" · Pinned"] = " · Épinglé",
        ["Files"] = "Fichiers",
        ["Text"] = "Texte",
        ["Image"] = "Image",
        ["Rich text"] = "Texte enrichi",
        ["Edit pin…"] = "Modifier l’épingle…",
        ["Move pin up"] = "Monter l’épingle",
        ["Move pin down"] = "Descendre l’épingle",
        ["Mark / unmark for stack"] = "Ajouter à la pile / retirer",
        ["Preview…"] = "Aperçu…",
        ["Clear unpinned…"] = "Effacer les éléments non épinglés…",
        ["Clear all…"] = "Tout effacer…",
        ["Preferences…"] = "Préférences…",
        ["Quit Maccy"] = "Quitter Maccy",
        ["Ignore next copy"] = "Ignorer la prochaine copie",
        ["Pause capture"] = "Suspendre l’enregistrement",
        ["Cancel paste stack ({0} remaining)"] = "Annuler la pile ({0} restant(s))",
        ["The opening shortcut is in use. Choose another in Preferences."] = "Le raccourci d’ouverture est déjà utilisé. Modifiez-le dans les préférences.",
        ["That shortcut is already in use."] = "Ce raccourci est déjà utilisé.",
        ["Maccy could not finish that operation. "] = "Maccy n’a pas pu terminer cette opération. ",
        ["Another app kept the clipboard busy. This copy was skipped."] = "Une autre application occupe le presse-papiers. Cette copie a été ignorée.",
        ["Item copied. Press Ctrl+V in the destination app to paste."] = "Élément copié. Appuyez sur Ctrl+V dans l’application de destination.",
        ["The clipboard is busy. Select the item again to retry."] = "Le presse-papiers est occupé. Sélectionnez de nouveau l’élément.",
        ["Another app changed the clipboard. Select the item again to retry."] = "Une autre application a modifié le presse-papiers. Sélectionnez de nouveau l’élément.",
        ["The paste could not reach the destination. Focus it and press Ctrl+V to retry."] = "Activez la fenêtre de destination et appuyez sur Ctrl+V pour réessayer.",
        ["The clipboard stayed busy. Reopen history to select the remaining items."] = "Le presse-papiers est resté occupé. Rouvrez l’historique pour sélectionner les éléments restants.",
        ["Clear all clipboard history, including pinned items?"] = "Effacer tout l’historique, y compris les épingles ?",
        ["Clear all unpinned clipboard history?"] = "Effacer tous les éléments non épinglés ?",
        ["Recognized text"] = "Texte reconnu",
        ["Saving edited content converts this pin to plain text."] = "Enregistrer le contenu modifié convertira cette épingle en texte brut.",
        ["This pin is no longer in history."] = "Cette épingle ne figure plus dans l’historique.",
        ["Only text content can be edited."] = "Seul le texte peut être modifié.",
        ["Clipboard text cannot contain a null character."] = "Le texte ne peut pas contenir de caractère nul.",
        ["Choose a valid shortcut."] = "Choisissez un raccourci valide.",
        ["Choose distinct shortcuts that are not reserved."] = "Choisissez des raccourcis distincts et disponibles.",
        ["Enter format names up to 255 characters or IDs from 1 to 65535."] = "Indiquez un nom de format de 255 caractères maximum ou un identifiant entre 1 et 65 535.",
        ["Invalid regular expression."] = "Expression régulière invalide.",
        ["Choose a history limit between 1 and 999."] = "Choisissez une limite entre 1 et 999.",
        ["Choose a preview delay between 200 and 100000 ms."] = "Choisissez un délai entre 200 et 100 000 ms.",
        ["Enter the Windows release repository (owner/name)."] = "Indiquez le dépôt des versions Windows (propriétaire/nom).",
        ["Checking…"] = "Recherche en cours…",
        ["No Windows release found."] = "Aucune version Windows publiée.",
        ["Maccy is up to date."] = "Maccy est à jour.",
        ["Version {0} is available."] = "La version {0} est disponible.",
        ["Update check failed."] = "Échec de la recherche de mises à jour.",
        ["Maccy could not start"] = "Impossible de démarrer Maccy",
    };
    // Map equivalent controls to the translation tables shipped with the tagged macOS source.
    // Windows-specific controls use the built-in translations or the English source label.
    private static readonly Dictionary<string, string> SharedKeys = new()
    {
        ["General"] = "GeneralSettings.Title", ["Appearance"] = "AppearanceSettings.Title",
        ["Start Maccy when I sign in"] = "GeneralSettings.LaunchAtLogin",
        ["Check for updates at startup and daily"] = "GeneralSettings.CheckForUpdates",
        ["Check for updates"] = "GeneralSettings.CheckNow", ["Open history"] = "GeneralSettings.Open",
        ["Preview"] = "GeneralSettings.ShowPreview", ["Search mode"] = "GeneralSettings.Search",
        ["Paste automatically on selection"] = "GeneralSettings.PasteAutomatically",
        ["Remove formatting by default"] = "GeneralSettings.PasteWithoutFormatting",
        ["Exact"] = "GeneralSettings.Exact", ["Fuzzy"] = "GeneralSettings.Fuzzy", ["Regex"] = "GeneralSettings.Regex",
        ["Mixed"] = "GeneralSettings.Mixed", ["Open history at"] = "AppearanceSettings.PopupAt",
        ["Pointer"] = "AppearanceSettings.PopupAtCursor", ["Screen center"] = "AppearanceSettings.PopupAtScreenCenter",
        ["Active window"] = "AppearanceSettings.PopupAtWindowCenter", ["Last position"] = "AppearanceSettings.PopupAtLastPosition",
        ["Reset saved popup position"] = "AppearanceSettings.PopupAtLastLocationReset",
        ["Always"] = "AppearanceSettings.SearchVisibilityAlways", ["During search"] = "AppearanceSettings.SearchVisibilityDuringSearch",
        ["Display"] = "AppearanceSettings.ActiveScreen", ["Highlight search matches"] = "AppearanceSettings.HighlightMatches",
        ["Open preview automatically"] = "AppearanceSettings.OpenPreviewAutomatically",
        ["Color"] = "AppearanceSettings.HighlightMatchColor", ["Bold"] = "AppearanceSettings.HighlightMatchBold",
        ["Italic"] = "AppearanceSettings.HighlightMatchItalic", ["Underline"] = "AppearanceSettings.HighlightMatchUnderline",
        ["Show whitespace symbols"] = "AppearanceSettings.ShowSpecialSymbols", ["Show search field"] = "AppearanceSettings.ShowSearchField",
        ["Show title"] = "AppearanceSettings.ShowTitleBeforeSearchField", ["Show source application icons"] = "AppearanceSettings.ShowApplicationIcons",
        ["Show hex color swatches"] = "AppearanceSettings.ShowHexColorSwatch", ["Show footer"] = "AppearanceSettings.ShowFooter",
        ["Files"] = "StorageSettings.Files", ["Text"] = "StorageSettings.Text", ["Sort history by"] = "StorageSettings.SortBy",
        ["Last copied"] = "StorageSettings.LastCopiedAt", ["First copied"] = "StorageSettings.FirstCopiedAt",
        ["Most copied"] = "StorageSettings.NumberOfCopies", ["Pause capture"] = "AdvancedSettings.TurnOff",
        ["Clear unpinned history on exit"] = "AdvancedSettings.ClearHistoryOnQuit",
        ["Also empty the Windows clipboard when clearing history"] = "AdvancedSettings.ClearSystemClipboard",
        ["Capture only from the listed apps"] = "IgnoreSettings.IgnoredAllAppsExceptListed",
        ["_Alias"] = "PinsSettings.Alias", ["_Content"] = "PinsSettings.Content",
        ["Saving edited content converts this item to plain text."] = "PinsSettings.RichTextEditWarning",
        ["Application"] = "PreviewItemView.Application", ["Dimensions"] = "PreviewItemView.Dimensions",
        ["Image size"] = "PreviewItemView.Size", ["Number of copies"] = "PreviewItemView.NumberOfCopies",
        ["Edit item"] = "PreviewItemView.EditItem", ["Edit item…"] = "PreviewItemView.EditItem",
        ["Copy recognized text"] = "PreviewItemView.CopyExtractedText", ["Preferences…"] = "Localizable.preferences",
        ["Quit Maccy"] = "Localizable.quit", ["Clear all…"] = "Localizable.clear_all", ["Cancel"] = "Localizable.clear_alert_cancel",
        ["Search clipboard history"] = "Localizable.search_placeholder", ["Pin"] = "Localizable.history_item_pin_action",
        ["Unpin"] = "Localizable.history_item_unpin_action", ["Delete item"] = "Localizable.history_item_delete_action",
        ["Image"] = "Localizable.history_item_image_accessibility_generic"
    };
    private static readonly Dictionary<string, Dictionary<string, string>> Catalogs = new(StringComparer.OrdinalIgnoreCase);
    internal static readonly string[] Languages;

    static L()
    {
        var assembly = typeof(L).Assembly;
        foreach (var resource in assembly.GetManifestResourceNames())
        {
            var name = resource.Replace('\\', '/');
            if (!name.StartsWith("MaccyLabels/", StringComparison.Ordinal)) continue;
            var parts = name.Split('/');
            if (parts.Length != 3 || !parts[1].EndsWith(".lproj", StringComparison.Ordinal)) continue;
            var language = Path.GetFileNameWithoutExtension(parts[1]);
            if (!Catalogs.TryGetValue(language, out var labels)) Catalogs.Add(language, labels = new());
            using var reader = new StreamReader(assembly.GetManifestResourceStream(resource));
            var table = Path.GetFileNameWithoutExtension(parts[2]);
            foreach (Match match in Regex.Matches(reader.ReadToEnd(), @"""([^""]+)""\s*=\s*""((?:\\.|[^""\\])*)""\s*;"))
                labels[table + "." + match.Groups[1].Value] = match.Groups[2].Value.Replace("\\\"", "\"").Replace("\\n", "\n");
        }
        Languages = new[] { "en", "fr" }.Concat(Catalogs.Keys.Where(code => code != "en" && code != "fr").OrderBy(LanguageName)).ToArray();
    }
    internal static string LanguageName(string code)
    {
        try { return CultureInfo.GetCultureInfo(code).NativeName; }
        catch (CultureNotFoundException) { return code; }
    }

    internal static string T(string text)
    {
        if (text == null) return null;
        var culture = CultureInfo.CurrentUICulture;
        string code = Language;
        if (code == null)
        {
            while (culture.Name.Length > 0 && !Catalogs.ContainsKey(culture.Name)) culture = culture.Parent;
            code = culture.Name;
        }
        if (code == "fr" && French.TryGetValue(text, out var french)) return french;
        if (code != "en" && Catalogs.TryGetValue(code, out var labels) &&
            SharedKeys.TryGetValue(text, out var key) && labels.TryGetValue(key, out var value)) return value;
        return text;
    }

    internal static void Translate(DependencyObject node)
    {
        if (node is Window window) window.Title = T(window.Title);
        if (node is HeaderedContentControl header && header.Header is string title) header.Header = T(title);
        if (node is ContentControl content && content.Content is string label) content.Content = T(label);
        if (node is TextBlock block) block.Text = T(block.Text);
        foreach (var child in LogicalTreeHelper.GetChildren(node).OfType<DependencyObject>().ToArray()) Translate(child);
    }
}
