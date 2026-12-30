# P-Touch Manager. Français. Espace insécable devant « : » et « ? ».

## document/code

shorten-the-content-or-lower-the-error = Raccourcissez le contenu ou réduisez la correction d’erreurs.
shorten-the-content = Raccourcissez le contenu.
code-128-takes-unaccented-letters-digits-and = Le Code 128 accepte les lettres sans accent, les chiffres et la ponctuation.
code-39-takes-letters-digits-spaces-and = Le Code 39 accepte les lettres, les chiffres, les espaces et - . $ / + %.
code-93-takes-letters-digits-spaces-and = Le Code 93 accepte les lettres, les chiffres, les espaces et - . $ / + %.
ean-13-takes-12-digits-or-13 = L’EAN-13 accepte 12 chiffres, ou 13 avec la bonne clé de contrôle.
ean-8-takes-7-digits-or-8 = L’EAN-8 accepte 7 chiffres, ou 8 avec la bonne clé de contrôle.
upc-a-takes-11-digits-or-12 = L’UPC-A accepte 11 chiffres, ou 12 avec la bonne clé de contrôle.
itf-takes-digits-only = L’ITF n’accepte que des chiffres.
codabar-takes-digits-and-between-a-b = Le Codabar accepte les chiffres et - $ : / . + entre A, B, C ou D.

## document/file

document-file-read = impossible de lire { $name } : { $source }
document-file-read-help = Vérifiez que le fichier existe toujours et que vous pouvez l’ouvrir.
document-file-write = impossible d’enregistrer { $name } : { $source }
document-file-write-help = Vérifiez l’espace libre et vos droits sur le dossier, ou enregistrez l’étiquette ailleurs.
document-file-format = { $name } : { $source }
the-file-is-larger-than-256-mb = le fichier dépasse 256 Mo

## document/format

document-newer-format = l’étiquette a été enregistrée au format { $found }, plus récent que le format { $read } lu ici
document-newer-format-help = Mettez à jour P-Touch Manager, puis rouvrez l’étiquette.
document-malformed = cette étiquette est illisible : { $cause }
document-malformed-help = Vérifiez que le fichier est une étiquette enregistrée par P-Touch Manager et qu’il est complet.
document-duplicate-id = deux objets de l’étiquette ont le même identifiant { $cause }
document-duplicate-id-help = Donnez à chaque objet du fichier son propre identifiant.

## document/load

document-image-too-large = { $name } dépasse 64 Mo
document-image-too-large-help = Réduisez la taille de l’image, puis ajoutez-la de nouveau.
document-image-format = { $name } n’est pas une image lisible
document-image-format-help = Choisissez un fichier PNG, JPEG, SVG, BMP, GIF, TIFF ou WebP.

## document/render

document-render = impossible de dessiner l’étiquette : { $cause }
document-render-help = Vérifiez les images et les polices de l’étiquette, et agrandissez les très petits objets.

## document/units

decimal-separator = ,

## document/validate

document-label-size-width = la largeur de l’étiquette est de { $value }
document-label-size-length = la longueur de l’étiquette est de { $value }
width-by-height = { $width } sur { $height }
width-wide = { $width } de large
document-label-size-help = Utilisez une valeur supérieure à 0 mm et d’au plus 1000 mm.
document-margins = les marges ne laissent aucune place sur l’étiquette
document-margins-help = Réduisez les marges ou agrandissez l’étiquette. Une marge ne peut pas être négative.
document-tape-width = l’étiquette est conçue pour un ruban de { $label }, et le ruban fait { $tape }
document-tape-width-help = Installez un ruban de { $label }, ou passez la largeur de l’étiquette à { $tape }.
document-object-geometry = l’objet { $id } n’a pas de taille ou de position utilisable
document-object-geometry-help = Donnez-lui une largeur et une hauteur supérieures à 0 mm, à moins de 1000 mm de l’étiquette.
document-outside-label = l’objet { $id } dépasse de l’étiquette
document-outside-label-help = Déplacez-le ou réduisez-le, ou allongez l’étiquette.
document-in-margins = l’objet { $id } empiète sur les marges
document-in-margins-help = Déplacez-le ou réduisez-le, ou réduisez les marges.
document-unprintable = l’objet { $id } dépasse la zone que l’imprimante peut imprimer sur ce ruban
document-unprintable-help = Gardez-le dans les { $printable } au centre du ruban, ou utilisez un ruban plus large.
document-font-size = la taille de police de l’objet { $id } est hors limites
document-font-size-help = Utilisez une taille de 0,1 à 512 points, ou ajustez le texte à son cadre.
document-invisible-shape = l’objet { $id } n’a ni contour utilisable ni remplissage
document-invisible-shape-help = Donnez-lui un contour de 0 à 1000 mm d’épaisseur, ou un remplissage.
document-frame-size = l’épaisseur ou les coins de l’objet { $id } sont hors limites
document-frame-size-help = Utilisez une épaisseur de 0,05 à 20 mm et des coins de 0,5 à 50 mm.
document-code-content = le contenu de l’objet { $id } ne convient pas à son type de code
document-code-fit = le code de l’objet { $id } ne tient pas dans son cadre
document-code-fit-help = Donnez-lui au moins { $needed }, ou raccourcissez son contenu.
document-code-small = le code de l’objet { $id } est peut-être trop petit pour être lu
document-code-slanted = le code de l’objet { $id } est incliné et risque de ne pas être lu
document-code-slanted-help = Tournez-le par quart de tour : 0, 90, 180 ou 270°.
document-table-grid = les cellules du tableau { $id } ne forment pas une grille
document-table-grid-help = Supprimez le tableau et ajoutez-le de nouveau.
document-cell-room = le texte de la ligne { $row }, colonne { $column } du tableau { $id } n’a pas de place
document-cell-room-help = Agrandissez la ligne ou la colonne, ou réduisez la taille du texte.
document-empty-image = l’objet { $id } n’a pas d’image
document-empty-image-help = Choisissez de nouveau un fichier image, ou supprimez l’objet.

## editor/commands

text = Texte

## editor/label

margin-top = Haut
margin-right = Droite
margin-bottom = Bas
margin-left = Gauche

## error

error-start = impossible de démarrer P-Touch Manager : { $cause }
error-start-help = Vérifiez qu’une session D-Bus est active, ou démarrez sans fichier.

## printer/mod

usb-bus-bus-device-address = USB, bus { $bus }, périphérique { $address }

## printer/problem

printer-access-denied = L’accès à l’imprimante est refusé
printer-access-denied-help = Installez la règle udev 70-ptouch-manager.rules, fournie avec le paquet, puis reconnectez l’imprimante.
printer-busy = L’imprimante est utilisée par une autre application
printer-busy-help = Fermez l’autre application, puis actualisez.
printer-editor-lite = L’imprimante est en mode Editor Lite
printer-editor-lite-help = Désactivez Editor Lite sur l’imprimante.
printer-unsupported = Ce modèle d’imprimante n’est pas pris en charge (identifiant USB { $usb_id })
printer-unsupported-help = Signalez cet identifiant USB pour demander la prise en charge du modèle.
printer-no-reply = L’imprimante ne répond pas
printer-no-reply-help = Vérifiez que l’imprimante est allumée et inactive, puis actualisez.
printer-reported = L’imprimante signale : { $message }
printer-reported-help = Corrigez le problème sur l’imprimante, puis actualisez.
printer-disconnected = L’imprimante est déconnectée
printer-disconnected-help = Reconnectez l’imprimante.
printer-no-tape = Aucune cassette de ruban n’est installée
printer-no-tape-help = Insérez une cassette de ruban et fermez le capot.
printer-wrong-tape = L’imprimante contient un ruban de { $installed_mm } mm, et l’étiquette est prévue pour un ruban de { $label_mm } mm
printer-wrong-tape-help = Installez le ruban de l’étiquette, ou changez la largeur de ruban de l’étiquette.
printer-tape-settings = Le ruban de l’imprimante ne permet pas les réglages choisis
printer-tape-settings-help = Rouvrez l’aperçu et choisissez ce que ce ruban permet.
printer-interrupted = Échec de l’impression : { $message }
printer-interrupted-help = Vérifiez ce qui est sorti de l’imprimante avant de réimprimer.
printer-unconfirmed = L’étiquette a été envoyée, mais l’imprimante n’a pas confirmé son impression
printer-unconfirmed-help = Vérifiez l’imprimante avant de réimprimer : l’étiquette est peut-être déjà sortie.
printer-usb = Échec de la communication USB : { $message }
printer-usb-help = Reconnectez l’imprimante, puis actualisez.
access-denied = Accès refusé
in-use = Occupée
editor-lite-mode = Mode Editor Lite
not-supported = Non prise en charge
no-reply = Pas de réponse
printer-error = Erreur d’imprimante
disconnected = Déconnectée
no-tape = Pas de ruban
other-tape = Autre ruban
printing-failed = Échec de l’impression
unconfirmed = Non confirmée
usb-error = Erreur USB

## printer/state

available = Disponible
reading-status = Lecture de l’état…
ready = Prête
printing-copy-of-copies = Impression { $copy } sur { $copies }…
printing = Impression…

## ui/canvas

label-canvas = Zone de l’étiquette
duplicate-mnemonic = _Dupliquer
delete-mnemonic = _Supprimer
bring-to-front-mnemonic = Mettre au premier _plan
send-to-back-mnemonic = Mettre à l’_arrière-plan
no-label = Aucune étiquette
label-of-width-by-length-nothing-selected = Étiquette de { $width } sur { $length }, aucune sélection
object-selected-width-by-height = Sélection : { $object }, { $width } sur { $height }
cannot-be-drawn = ⚠ Impossible à dessiner
image = Image
line = Trait
frame = Cadre
table = Tableau
rectangle = Rectangle
ellipse = Ellipse
triangle = Triangle

## ui/files

save-changes = Enregistrer les modifications ?
the-changes-to-this-label-are-lost = Les modifications de cette étiquette seront perdues si vous ne les enregistrez pas.
cancel-mnemonic = _Annuler
discard-mnemonic = A_bandonner
save-mnemonic = _Enregistrer
cannot-open-label = Impossible d’ouvrir l’étiquette
saving-failed = Échec de l’enregistrement
replace-file = Remplacer le fichier ?
name-already-exists = { $name } existe déjà.
replace-mnemonic = _Remplacer
the-file-is-not-on-this-computer = Le fichier n’est pas sur cet ordinateur. Copiez-le ici, ou choisissez un autre dossier.
close-mnemonic = _Fermer
the-task-that-writes-the-file-stopped = la tâche qui écrit le fichier s’est arrêtée
open-label = Ouvrir une étiquette
save-label = Enregistrer l’étiquette
file-name-label = étiquette
labels = Étiquettes
all-files = Tous les fichiers

## ui/in_place

text-on-the-label = Texte sur l’étiquette

## ui/inspector/code

type = Type
content = Contenu
blank-zone = Zone vierge
helps-scanners-but-makes-the-code-smaller = Aide les lecteurs, mais réduit le code
text-under-the-bars = Texte sous les barres
check-digit = Clé de contrôle
bars-above-and-below = Barres en haut et en bas
error-correction = Correction d’erreurs
error-correction-low = Faible
error-correction-medium = Moyenne
error-correction-quartile = Quartile
error-correction-high = Élevée
two-dimensional-code = Code à deux dimensions
barcode = Code-barres
qr-code = Code QR
itf-2-of-5 = ITF (2 parmi 5)

## ui/inspector/frame

style = Style
thickness-mm = Épaisseur (mm)
corners-mm = Coins (mm)
background = Fond
background-none = Aucun
background-white = Blanc
follow-the-label = Suivre l’étiquette
stay-inside-the-margins-as-the-label = Reste dans les marges quand l’étiquette change
simple = Simple
double = Double
thick-and-thin = Épais et fin
rounded = Arrondi
chamfered = Chanfreiné
notched = Encoché
brackets = Crochets
stitched = Surpiqué
corner-stars = Étoiles aux coins
corner-diamonds = Losanges aux coins
corner-scrolls = Volutes aux coins
pearl-border = Bordure de perles
scalloped = Festonné
badge = Badge

## ui/inspector/geometry

duplicate = Dupliquer
delete = Supprimer
position-and-size = Position et taille
left-mm = Gauche (mm)
top-mm = Haut (mm)
width-mm = Largeur (mm)
height-mm = Hauteur (mm)
rotation = Rotation (°)
length-mm = Longueur (mm)

## ui/inspector/image

the-image-keeps-its-proportions = L’image conserve ses proportions.
source = Source
replace-image-file-mnemonic = _Remplacer…

## ui/inspector/label

label = Étiquette
tape-width = Largeur du ruban
length-follows-content = Suivre le contenu
orientation = Orientation
orientation-horizontal = Horizontale
orientation-vertical = Verticale
margins-mm = Marges (mm)

## ui/inspector/printer

refresh-f5 = Actualiser (F5)
refresh = Actualiser
printer = Imprimante
no-printer-detected = Aucune imprimante détectée
connect-a-brother-p-touch-over-usb = Connectez une Brother P-touch en USB et allumez-la.
no-serial-number = Pas de numéro de série
status = État
tape = Ruban
connection = Connexion
width-mm-kind = { $width } mm, { $kind }
no-tape-reported = Aucun ruban signalé
unknown = Inconnu
not-connected = Non connectée

## ui/inspector/problems

problems = Problèmes

## ui/inspector/stroke

pattern = Motif
line-pattern-solid = Continu
line-pattern-dashed = Tirets
line-pattern-dotted = Pointillés
fill = Remplissage
fill-none = Aucun
fill-black = Noir
fill-white = Blanc
shape = Forme

## ui/inspector/table

font = Police
fit-to-cells = Ajuster aux cellules
size-points = Taille (points)
bold = Gras
italic = Italique
underline = Souligné
alignment = Alignement
alignment-left = À gauche
alignment-center = Au centre
alignment-right = À droite
border-mm = Bordure (mm)
inner-lines-mm = Lignes intérieures (mm)
cell = Cellule
column-width-mm = Largeur de colonne (mm)
row-height-mm = Hauteur de ligne (mm)
insert-row = Insérer une ligne
insert-row-above-button = Au-dessus
insert-row-above = Insérer une ligne au-dessus
insert-row-below-button = En dessous
insert-row-below = Insérer une ligne en dessous
insert-column = Insérer une colonne
insert-column-left-button = À gauche
insert-column-on-the-left = Insérer une colonne à gauche
insert-column-right-button = À droite
insert-column-on-the-right = Insérer une colonne à droite
table-delete = Supprimer
delete-row-button = Ligne
delete-row = Supprimer la ligne
delete-column-button = Colonne
delete-column = Supprimer la colonne
merge = Fusionner
merge-right-button = À droite
merge-with-the-cells-on-the-right = Fusionner avec les cellules de droite
merge-down-button = En bas
merge-with-the-cells-below = Fusionner avec les cellules du dessous
merge-split-button = Scinder
split-the-cell = Scinder la cellule
make-equal = Égaliser
equalize-rows-button = Lignes
make-rows-equal = Égaliser les lignes
equalize-columns-button = Colonnes
make-columns-equal = Égaliser les colonnes
row-row-column-column = Ligne { $row }, colonne { $column }
click-a-cell-to-change-it = Cliquez sur une cellule pour la modifier.

## ui/inspector/text

font-default = Par défaut
fit-to-box = Ajuster au cadre

## ui/palette

add-text = Ajouter un texte
add-image = Ajouter une image
add-line = Ajouter un trait
add-rectangle = Ajouter un rectangle
add-ellipse = Ajouter une ellipse
add-triangle = Ajouter un triangle
add-frame = Ajouter un cadre
add-table = Ajouter un tableau
add-barcode = Ajouter un code-barres
add-qr-code = Ajouter un code QR

## ui/print/mod

preview-of-the-label = Aperçu de l’étiquette
print-mnemonic = _Imprimer
print = Imprimer
the-label-could-not-be-drawn = Impossible de dessiner l’étiquette.
no-printer-is-selected-connect-one-over = Aucune imprimante n’est sélectionnée. Connectez-en une en USB, ou choisissez-la dans les propriétés.
refresh-the-printers-f5 = Actualisez les imprimantes (F5).
reading-the-status-of-the-printer = Lecture de l’état de l’imprimante…
the-printer-is-printing = L’imprimante est en train d’imprimer.
the-printer-is-disconnected-reconnect-it = L’imprimante est déconnectée. Reconnectez-la.
no-tape-cassette-is-installed-insert-one = Aucune cassette de ruban n’est installée. Insérez-en une.
this-printer-cannot-print-on-width-mm = Cette imprimante ne peut pas imprimer sur un ruban de { $width } mm. Installez un ruban TZe.
the-label-is-not-as-wide-as = La largeur de l’étiquette ne correspond à aucun ruban.
printer-tape-detail = { " " }· { $width } mm { $kind }
printer-label-width-length = { $printer } · étiquette { $width } × { $length }

## ui/print/settings

copies = Exemplaires
cut-between-copies = Découpe entre les exemplaires
mirror = Miroir
for-a-clear-tape-read-from-the = Pour un ruban transparent lu par l’autre face
high-resolution = Haute résolution
this-tape-cannot-be-half-cut = Ce ruban ne permet pas la mi-découpe
needs-a-laminated-tape = Nécessite un ruban laminé
half-cut = Mi-découpe
full-cut = Découpe complète
no-cut-one-strip = Sans découpe, d’un seul tenant
never-cut = Ne jamais couper

## ui/printers

the-printer-task-crashed = la tâche d’impression s’est arrêtée brutalement

## ui/window

properties-f9 = Propriétés (F9)
properties = Propriétés
printing-indicator = Impression en cours
label-printed = Étiquette imprimée
copies-label-printed =
    { $copies ->
        [one] { $copies } étiquette imprimée
       *[other] { $copies } étiquettes imprimées
    }
the-window-closes-when-the-label-is = La fenêtre se fermera une fois l’étiquette imprimée
check-the-printer = Vérifiez l’imprimante
printing-failed-title = Échec de l’impression
confirmed-of-copies-copy-was-printed =
    { $copies ->
        [one] { $confirmed } exemplaire sur { $copies } a été imprimé.
       *[other] { $confirmed } exemplaires sur { $copies } ont été imprimés.
    }
zoom-out = Zoom arrière
fit-label = Ajuster à l’étiquette
zoom-in = Zoom avant
replace-image = Remplacer l’image
images = Images
untitled-label = Étiquette sans titre
no-printer = Aucune imprimante
no-printer-selected = Aucune imprimante sélectionnée
new-label-ctrl-n = Nouvelle étiquette (Ctrl+N)
new-label = Nouvelle étiquette
new-label-mnemonic = _Nouvelle étiquette
open-mnemonic = _Ouvrir…
save-as-mnemonic = Enregistrer _sous…
undo-mnemonic = Ann_uler
redo-mnemonic = _Rétablir
properties-mnemonic = Propr_iétés
zoom-in-mnemonic = Zoom a_vant
zoom-out-mnemonic = Zoom a_rrière
fit-label-mnemonic = A_juster à l’étiquette
refresh-printers-mnemonic = Actualiser les impri_mantes
about-p-touch-manager-mnemonic = _À propos de P-Touch Manager
main-menu-f10 = Menu principal (F10)
main-menu = Menu principal
open-label-mnemonic = _Ouvrir une étiquette…
no-label-open = Aucune étiquette ouverte
create-a-label-or-open-one-you = Créez une étiquette, ou ouvrez-en une que vous avez enregistrée.
