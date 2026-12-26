# Window text and messages. Text in { } is filled in by the app and must stay.

# The name of this language in this language. People find theirs by it in the menu of languages.
language-name = English

app-title = Umbriel settings
# The app's entry in the menu of installed apps. After a change, also update
# packaging/umbriel-config.desktop. A test shows the expected text.
desktop-comment = Change how Umbriel looks and works
# Words people may search for, each followed by a semicolon.
desktop-keywords = appearance;compositor;display;keyboard;monitor;shortcuts;wayland;windows;
# Placed between the items of a list.
list-separator = { ", " }

search = Search all settings
save = Save
discard = Discard
unsaved = Unsaved changes
nothing-found = Nothing to show.

set = Set
reset = Reset
not-set = Not set
set-elsewhere = Set by another file
# Read out by screen readers. { $setting } is a name such as "Top left corner action" and { $control }
# the text of a button or field that belongs to it, such as "Reset".
control-name = { $setting }: { $control }
# In the row of a screen corner.
corner-action = Action
corner-delay = Delay in milliseconds
set-separately = Set for each direction below
automatic = Automatic
custom = Custom…
none = None
add = Add
remove = Remove
move-earlier = Move up
system-default = System default
menu-filter = Search this list

font-sans = System font
font-serif = System font with serifs
font-monospace = System font for code
font-size = Size
# Read out by screen readers. { $setting } is a name such as "Tab font".
font-size-name = { $setting }, size

# The color picker.
color-area = Saturation and brightness
color-hue = Hue
color-saturation = Saturation
color-brightness = Brightness
color-opacity = Opacity
# Shown after the number in a small box.
color-degrees = °
color-percent = %

keyboard-choose = Choose a layout…
keyboard-add-name = Add a keyboard layout
keyboard-full = { $count ->
    [one] No more than { $count } layout can be used.
   *[other] No more than { $count } layouts can be used.
}
# Read out by screen readers. { $setting } is "Keyboard layout", { $number } its place in the list.
keyboard-layout-name = { $setting } { $number }
keyboard-variant-name = Variant of { $layout }
keyboard-variant-standard = Standard
keyboard-variant-no-layout = Choose a keyboard layout first.

# $address tells equal cards apart, such as 0000:03:00.0.
graphics-card = { $name } ({ $address })
graphics-card-unknown = Unknown graphics card ({ $address })
graphics-card-choose = Choose a graphics card…
# Read out by screen readers. { $setting } is "Graphics cards to ignore, by path", { $number } its place in the list.
graphics-card-row-name = { $setting }, card { $number }
# Read out by screen readers. { $summary } is the name of the setting.
graphics-card-add-name = Add to “{ $summary }”
graphics-card-all-ignored = Every graphics card that could show a picture is ignored. Umbriel will not start like this.
# Shown instead of a control, for a kind of setting this app does not know.
no-editor = This app cannot change this setting yet

# At the end of the menu. { $versions } is a list such as "1.1.0, 1.2.0".
umbriel-tested = Tested with Umbriel { $versions }.
umbriel-untested = You have Umbriel { $installed }. Some settings may lack a description, or cannot be changed here yet.

list-help = Changes to these entries apply when you save.
list-add = Add entry
list-empty = No entries yet.
list-entry-empty = Empty entry
list-entry-no-settings = No settings on this entry yet. Add one below.
list-expand = Edit
list-collapse = Hide
list-expand-name = Edit { $summary }
list-collapse-name = Hide { $summary }
list-copy = Copy
list-copy-name = Copy { $summary }
list-move-down = Move down
list-move-up-name = Move { $summary } up
list-move-down-name = Move { $summary } down
list-remove-name = Remove { $summary }
list-add-setting = Add setting…
list-add-setting-search = Search settings
list-setting-remove-name = Remove { $setting }
list-summary = { $subject }: { $details }
list-summary-only = { $text }
list-summary-pair = { $name }: { $value }
list-summary-off = { $name }: off
list-summary-more = { $details }, +{ $count }

window-rule-help = Rules are checked from top to bottom, so later rules win. Changes apply when you save.
window-rule-order = #{ $number }
window-rule-add-open = Add from open window…
window-rule-pick-open = Choose from open windows…
window-rule-pick-open-name = Choose an open window for { $summary }
window-rule-open-refresh = Refresh
window-rule-open-empty = No open windows found.
window-rule-open-item = { $app } — { $title }

layer-rule-add-open = Add from open panel…
layer-rule-pick-open = Choose from open panels…
layer-rule-pick-open-name = Choose an open panel for { $summary }
layer-rule-open-empty = No open panels found.
layer-rule-open-item = { $panel } — { $layer }

# The group of the settings that are not for one device only.
input-group-general = General settings
input-group-general-help = Keyboards, mice, touchpads, the pointer and more.
input-device-add-connected = Add connected device…
input-device-pick-connected = Choose connected device…
input-device-pick-connected-name = Choose a connected device for { $summary }
input-device-connected-empty = No connected input devices found.
input-device-connected-all-added = All connected devices are already added.
input-device-connected-item = { $device } — { $kind }
input-device-kind-keyboard = Keyboard
input-device-kind-mouse = Mouse
input-device-kind-touchpad = Touchpad
input-device-duplicate = This device is already in the list.
input-device-duplicate-attempted = “{ $device }” is already in the list.

workspace-duplicate = Another workspace already uses this name.
workspace-duplicate-badge = Duplicate name

scratchpad-replaces-builtin = Adding your first named scratchpad replaces the built-in one. Update any scratchpad shortcuts to name the scratchpad you want.
scratchpad-duplicate = Another scratchpad already uses this name.
scratchpad-duplicate-badge = Duplicate name

sandbox-help = Rules add extra permissions to sandboxed apps. Changes apply when you save and take effect when an app restarts.
sandbox-empty-permissions-badge = No permissions
sandbox-empty-permissions-warning = Add at least one permission before saving, or Umbriel will reject this rule.
sandbox-broad-rule-warning = No app or sandbox filter is set, so this rule applies to every sandboxed app.
sandbox-permission-add = Add permission…
sandbox-permission-add-name = Add permission to { $summary }
sandbox-permission-search = Search permissions
sandbox-permission-custom-note = Custom Wayland global.
sandbox-permission-custom-placeholder = Wayland global name…
sandbox-permission-custom-name = Custom Wayland global for { $summary }
sandbox-permission-custom-add = Add custom
sandbox-permission-blocked = Umbriel always blocks nested security contexts, so this permission cannot be granted.
sandbox-permission-duplicate = This permission is already in the list.
sandbox-permission-remove-name = Remove { $permission }

action-search = Search actions
action-choose = Choose…
action-write = Write it as text…
# Shown instead of the name of an action.
action-custom = Written as text
action-text = Action text
action-incomplete = Not used yet, because something is missing.
effect-off = No effect
effects-bundled-heading = Built-in effects
effects-custom-heading = Custom effects
effects-custom-add = Add custom effect
effects-custom-new-title = New custom effect
effects-name = Name
effects-kind = Kind
effects-shader = Shader file
effects-customized = Customized
effects-reset-defaults = Reset to defaults
effects-toggle-name = Enable { $name }
effects-edit-name = Edit { $name }
effects-hide-name = Hide { $name }
effects-reset-name = Reset { $name } to defaults
effects-remove-name = Remove { $name }
effects-setting-remove-name = Remove { $setting } from { $name }
effects-preset-add-setting = Add setting…
effects-preset-add-setting-name = Add setting to { $name }
effects-error-empty = Enter a name.
effects-error-duplicate = “{ $name }” is already used by another effect or group.
effects-pool-add = Add group
effects-pool-empty = No effect groups yet.
effects-pool-new-title = New effect group
effects-pool-name = Group name
effects-pool-create = Create group
effects-pool-empty-badge = No effects
effects-pool-empty-warning = Add at least one effect before saving, or Umbriel will warn that this group is empty.
effects-pool-edit-name = Edit group { $name }
effects-pool-hide-name = Hide group { $name }
effects-pool-remove-name = Remove group { $name }
effects-pool-kind-name = Kind for group { $name }
effects-pool-selection-name = Picking order for group { $name }
effects-pool-add-member = Add effect…
effects-pool-add-member-name = Add effect to group { $name }
effects-pool-member-remove-name = Remove { $effect } from group { $name }
# About sets of shortcuts.
submap-reset = Back to the previous set

shortcuts-help = Changes to shortcuts apply when you save.
shortcuts-add = Add shortcut
shortcuts-filter = Filter shortcuts
shortcuts-empty = No shortcuts configured.
# Shortcuts whose action this app cannot read.
shortcuts-group-other = Other
# For screen readers.
shortcut-row-name = { $chord }: { $action }
shortcut-chord = Shortcut
shortcut-record = Record
shortcut-record-name = Record shortcut for { $chord }
shortcut-record-new = Record new shortcut
shortcut-record-prompt = Press keys, click a mouse button, or scroll here (Esc to cancel)
shortcut-record-modifiers = Include modifiers
shortcut-mod = Mod
shortcut-super = Super
shortcut-ctrl = Ctrl
shortcut-alt = Alt
shortcut-shift = Shift
shortcut-conflict = Already used by { $other }.
shortcut-chord-empty = Enter or record a shortcut first.
shortcut-action = Action
shortcut-options = More options
shortcut-options-hide = Hide options
shortcut-in-submap = In shortcut set
shortcut-in-submap-description = Only use this shortcut while the chosen shortcut set is active.
shortcut-submap-main = Main
shortcut-release = On release
shortcut-release-description = Action to run when you let go of the key.
shortcut-repeat = Repeat while held
shortcut-repeat-description = Run the action again while you keep holding the key.
shortcut-allow-locked = Allow while locked
shortcut-allow-locked-description = Still run this shortcut when the screen is locked.
shortcut-allow-inhibited = Allow while inhibited
shortcut-allow-inhibited-description = Still run this shortcut when an app asks to capture all keyboard shortcuts.
shortcut-cooldown = Cooldown
shortcut-cooldown-description = Wait this long before the shortcut can run again. 0 turns it off.
shortcut-cooldown-unit = { " ms" }
shortcut-switch-submap = Switch to set
shortcut-switch-submap-description = Switch to another shortcut set after this shortcut runs.
shortcut-summary-no-repeat = No repeat
shortcut-summary-locked = While locked
shortcut-summary-inhibited = While inhibited
shortcut-summary-cooldown = Cooldown { $ms } ms
shortcut-summary-release = On release
shortcut-summary-submap = Set: { $name }
shortcut-summary-switch = Switches to: { $name }
shortcut-remove-name = Remove { $chord }
shortcut-new-title = New shortcut
shortcut-new-add = Add

app-shortcuts-help = Changes apply when you save. New shortcut IDs still need approval in Umbriel.
app-shortcuts-refresh = Refresh
app-shortcuts-add = Add override
app-shortcuts-filter = Filter apps and shortcuts
app-shortcuts-empty = No apps have registered global shortcuts yet.
app-shortcuts-unavailable = Could not ask Umbriel for app shortcuts. You can still add overrides above.
app-shortcuts-app-empty = No shortcuts registered for this app yet.
app-shortcuts-source-live = Running
app-shortcuts-source-remembered = Remembered
app-shortcuts-source-configured = From configuration
app-shortcut-new-title = New app shortcut override
app-shortcut-app-id = Application ID
app-shortcut-id = Shortcut ID
app-shortcut-disable = Turn off this shortcut
app-shortcut-enabled = Enabled
app-shortcut-enable-name = Enable { $shortcut }
app-shortcut-record-prompt = Press keys here (Esc to cancel)
app-shortcut-record-new = Record new app shortcut
app-shortcut-record-name = Record shortcut for { $shortcut }
app-shortcut-reset-name = Reset { $shortcut }
app-shortcut-remove-name = Remove { $shortcut }
app-shortcut-status-disabled = Turned off
app-shortcut-status-pending = Waiting for approval in Umbriel
app-shortcut-status-unassigned = Not assigned
app-shortcut-status-other-chords = Other keys for this shortcut: { $chords }
app-shortcut-conflict-reserved = Reserved by Umbriel
app-shortcut-conflict-in-use = Already used by another shortcut
app-shortcut-conflict-same-app = Already used by another session of this app
app-shortcut-conflict-other = Conflict: { $reason }

env-help = Values passed to every app. Changes apply when you save, and take effect after you restart Umbriel.
env-add = Add variable
env-filter = Filter variables
env-empty = No environment variables set.
env-new-title = New variable
env-new-add = Add
env-name = Name
env-value = Value
env-name-for = Name for { $name }
env-value-for = Value for { $name }
env-remove-name = Remove { $name }
env-error-empty = Enter a variable name.
env-error-syntax = Variable names must start with a letter or underscore and use only ASCII letters, digits, and underscores.
env-error-reserved = “{ $name }” is reserved by Umbriel and cannot be set here.
env-error-duplicate = “{ $name }” is already in the list.
env-error-nul = Values cannot contain a NUL character.

# The editor of custom pointer acceleration. { $setting } is a name such as "Mouse acceleration".
accel-explanation = From left to right: how fast your hand moves. From bottom to top: how fast the pointer goes. The dashed line is a steady speed.
# Shown before the number in a small box: the distance between two points, as a speed of the hand.
accel-step-prefix = { "Step: " }
accel-point-prefix = { $number }:{ " " }
accel-add = Add point
accel-remove = Remove last point
accel-not-used = This curve is not in use yet. Change it, or use it as it is.
accel-use = Use this curve
# Read out by screen readers.
accel-graph-name = Graph of pointer speed against hand speed for { $setting }
accel-step-name = { $setting }, step between points
accel-point-name = { $setting }, pointer speed at point { $number }
accel-add-name = Add point to { $setting }
accel-remove-name = Remove last point from { $setting }

# The groups of the page "Windows".
appearance-group-blur = Blur
appearance-group-blur-help = Behind see-through windows and panels.
appearance-group-shadows = Shadows
appearance-group-shadows-help = Behind windows: softness and position.
appearance-group-tab-bar = Tab bar
appearance-group-tab-bar-help = For windows grouped as tabs.
appearance-group-title-bar = Title bar
appearance-group-title-bar-help = Its size, text and buttons.
# The groups of the page "Colors".
colors-group-borders = Borders
colors-group-borders-help = The lines around windows.
colors-group-tab-bar = Tab bar
colors-group-tab-bar-help = Tabs, their text and the bar.
colors-group-title-bar = Title bar
colors-group-title-bar-help = The bar, its text and its buttons.
colors-group-overview = Overview
colors-group-overview-help = The background, workspaces and key hints.
# The groups of the page "Arrangement".
layout-group-scrolling = Scrolling
layout-group-scrolling-help = For windows on a strip that scrolls.
layout-group-splits = Splits
layout-group-splits-help = For windows that divide the space.
layout-group-main-window = Main window
layout-group-main-window-help = For one main window beside the others.
layout-group-stacking = Stacking
layout-group-stacking-help = For windows that are placed freely.
layout-group-tabs = Tabs
layout-group-tabs-help = How windows grouped as tabs behave.
layout-group-reserved-space = Reserved space
layout-group-reserved-space-help = Kept empty at the edges of the screen.

# The groups of the page "Animations".
animation-group-windows = Windows
animation-group-windows-help = Opening, closing, moving, borders and more.
animation-group-desktop = Desktop
animation-group-desktop-help = Workspaces, the overview, scratchpads and panels.
animation-group-curves = Curves and springs
animation-group-curves-help = Motions of your own, for any animation.
# How an animation plays, next to its name. { $ms } is a number of milliseconds.
animation-duration = { $ms } ms
# Instead of the name of a curve, where none is chosen.
animation-curve-standard = Umbriel’s own curve

curves-graph-name = Curve graph for { $name }
# Headings in the menu of a curve, and its last two entries.
curves-group-builtin = Built-in curves
curves-group-custom = Custom curves
curves-group-springs = Custom springs
curves-create = Create curve…
curves-create-spring = Create spring…
# The question for a name. { $setting } is a name such as "Default curve".
curves-new-title = New curve
curves-new-help = “{ $setting }” will use it. Next, you can change its shape.
curves-new-spring-title = New spring
curves-new-spring-help = “{ $setting }” will use it. Next, you can change how it swings.
curves-bezier-add = Add curve
curves-bezier-empty = No custom curves yet.
curves-spring-add = Add spring
curves-spring-empty = No custom springs yet.
curves-name-label = Name
curves-name-hint = smooth_out
curves-name-duplicate = A curve or spring with that name already exists.
curves-edit-name = Edit curve “{ $name }”
curves-hide-name = Hide curve “{ $name }”
curves-remove-name = Remove curve “{ $name }”
curves-handle-1-name = First control handle for { $name }
curves-handle-2-name = Second control handle for { $name }
curves-x1-name = First handle X for { $name }
curves-y1-name = First handle Y for { $name }
curves-x2-name = Second handle X for { $name }
curves-y2-name = Second handle Y for { $name }
# Shown before the number in a small box.
curves-x1-prefix = { "X1: " }
curves-y1-prefix = { "Y1: " }
curves-x2-prefix = { "X2: " }
curves-y2-prefix = { "Y2: " }
# The coordinates of both handles.
curves-bezier-summary = { $x1 }, { $y1 }, { $x2 }, { $y2 }
curves-spring-stiffness = Stiffness
curves-spring-damping = Damping
curves-spring-summary = Stiffness { $stiffness }, Damping { $damping }
curves-remove-warning-title = Remove curve?
# $name is the curve name, $settings is a comma-separated list of setting names, $count is how many.
curves-remove-warning-body = { $count ->
    [one] “{ $name }” is currently used by { $settings }.
   *[other] “{ $name }” is currently used by { $settings }.
}
curves-remove-warning-reset = Removing it will reset those settings to their default.
curves-remove-warning-external = Some of these are set by another file and will not be changed automatically.
curves-remove-warning-confirm = Remove anyway

monitors-help = Drag the monitors to match how they stand on your desk. Changes to monitors apply when you save.
monitor-off = { $monitor }, off
monitor-absent = { $monitor }, not connected
# The groups of the page "Monitors".
output-group-color = Color and HDR
output-group-color-help = Brightness, contrast and richness of colors.
output-group-performance = Performance
output-group-performance-help = Smoother games, videos and fullscreen windows.
output-group-workspaces = Workspaces and layout
output-group-workspaces-help = How workspaces and windows are arranged here.
output-group-effects = Effects
output-group-effects-help = For the picture and for screen sharing.
# A resolution, with and without a refresh rate.
mode-size = { $width } × { $height }
mode-rate = { $width } × { $height }, { $rate } Hz
# Shown before the number in a small box.
position-x = { "X " }
position-y = { "Y " }

banner-missing = You have no Umbriel configuration yet. Create one to change settings.
banner-missing-button = Create…
banner-foreign = To change settings, the app backs up your files and writes its own.
banner-foreign-button = Back up and set up…
# $files is a list of file names, $count how many there are.
banner-drifted = { $count ->
    [one] A file was changed outside the app: { $files }. Unsaved changes here will be lost.
   *[other] Files were changed outside the app: { $files }. Unsaved changes here will be lost.
}
banner-drifted-button = Back up and read again…

setup-title = Set up the configuration folder
setup-backup = The whole folder { $folder } is copied to { $backups } first.
setup-replaced = These files are then replaced by { $root } and a folder named { $sections }. Comments stay only in the backup:
setup-external = These stay as they are, because other programs may write them:
setup-missing = Included but missing: { $file }
setup-changes = Values will change in: { $sections }
setup-confirm = Back up and continue
cancel = Cancel

closing-title = You have unsaved changes
closing-question = Do you want to save them before closing?
closing-save = Save and close
closing-discard = Discard and close
closing-stay = Stay

keep-title = Keep these changes?
# $count is the number of seconds left.
keep-countdown = { $count ->
    [one] Without an answer, everything you just saved is undone in { $count } second.
   *[other] Without an answer, everything you just saved is undone in { $count } seconds.
}
keep-confirm = Keep changes
keep-undo = Undo
keep-undone = Undone. Your previous settings are back.
keep-undo-failed = Could not undo the saved changes. { $reason }

backups-help = The app copies your whole configuration folder before it replaces your files. You can bring back any of these copies.
# The checkbox beside "Backups to keep".
backups-keep-all = Keep all
backups-not-deleted = The old backups could not be deleted. { $reason }
backups-none = There are no backups yet. The app makes the first one when it sets up your configuration.
# All parts are numbers with leading zeros, such as 2026-12-23, 09:05:00.
backup-date = { $year }-{ $month }-{ $day }, { $hour }:{ $minute }:{ $second }
backup-restore = Restore…
# Read aloud instead of "Restore…". $date is a date as above.
backup-restore-name = Restore the backup from { $date }

restore-title = Restore this backup?
restore-question = The files from { $date } are put back in { $folder }. The files that are there now are backed up first.
restore-setup = To change settings in the app again, you then need to set it up again.
restore-unsaved = Your unsaved changes will be lost.
restore-confirm = Back up and restore
restore-done = The backup is restored.
restore-done-backup = The backup is restored. The files from before are backed up in { $folder }
restore-unreadable = The backup is restored, but the app cannot read it. { $reason }
restore-failed = Could not restore the backup. { $reason }

# The page about the app. Its name is "app-title".
about-description = Change how Umbriel looks and works without editing its files by hand. The app backs up your files before it replaces them.
about-version = Version
about-version-app = This app: { $version }
about-version-umbriel = Installed Umbriel: { $version }
about-version-unknown = The installed Umbriel does not tell its version.
about-developer = Developer
about-source = Source code
# Read out by screen readers for a link. { $label } is "Developer" or "Source code".
about-link-name = { $label }: { $address }
# Also the title of the window with the license, whose text is always in English.
about-license = License
# Read out by screen readers for the link. { $license } is "Apache License 2.0".
about-license-name = Read the { $license }
close = Close

# The row at the bottom of the window when there is a newer version of this app.
update-available = Version { $version } of this app is available.
update-page = Open its release page
update-dismiss = Dismiss

saved = Saved.
# Shown above a list of settings, each on its own line as in "restart-setting".
restart-waiting =
    { $count ->
        [one] This setting takes effect after you restart Umbriel:
       *[other] These settings take effect after you restart Umbriel:
    }
restart-setting = • { $setting }
# Added to the description of settings that wait for a restart.
setting-needs-restart = { $description } Needs a restart of Umbriel.
not-saved = Not saved. { $reason }
app-settings-not-stored = Changed for now, but it could not be stored for the next start. { $reason }
setup-done = Done.
setup-done-backup = Done. Your files are backed up in { $folder }
setup-failed = Could not finish. { $reason }
preview-refused = Umbriel refused “{ $setting }”: { $reason }
preview-end-failed = Could not end the preview. { $reason }
# $message comes from Umbriel and is always in English.
warning = Warning: { $message }

error-io = Problem with { $file }: { $reason }
error-parse = { $file } is not valid: { $reason }
error-include-list = { $file } has a list of included files that is not valid.
error-include-depth = { $file } is included through too many other files.
error-rejected = Umbriel did not accept the configuration:
error-drifted = Changed outside the app: { $files }
error-changed = The configuration changed since it was read. Review it again.
error-not-managed = The app has not set up this configuration yet.
error-not-backup = { $folder } is not a backup of a configuration.
error-no-umbriel = Could not run Umbriel. Is it installed? { $reason }
error-umbriel-timeout = Umbriel did not answer in time.
error-umbriel-reply = Umbriel gave an unexpected answer. { $reason }
error-internal = Something went wrong in the app. { $reason }
error-no-home = Could not find your home folder.

usage =
    Usage: umbriel-config [--config-dir <folder>] [--state-dir <folder>]

    --config-dir: work on another folder instead of ~/.config/umbriel, without live preview
    --state-dir: keep backups somewhere else; required with --config-dir
