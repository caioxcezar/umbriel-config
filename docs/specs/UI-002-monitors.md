# UI-002: Monitors

## 1. Purpose
Arrange monitors by dragging them, and change the settings of each one.

## 2. Priority
must, first milestone.

## 3. Layout and controls
- A space with one rectangle per monitor that is on, in proportion to its logical size, with its make,
  model, connector and resolution.
- Below it, one button per monitor, including those that are off or configured but not connected.
- Below that, the settings of the selected monitor, as rows from UI-001. "Position" has X and Y boxes.
  The basic ones are always visible, and the others are in groups below them:

| Group | Settings of `output.<name>` |
| --- | --- |
| Always visible | `enabled`, `mode`, `scale`, `transform`, `position`, `focus_at_startup` |
| Color and HDR | `hdr`, `sdr_white`, `sdr_transfer`, `sdr_gamut`, `color_profile`, `bit_depth` |
| Performance | `vrr`, `tearing`, `direct_scanout` |
| Workspaces and layout | `workspaces`, `min_workspaces`, `cyclic_workspaces`, `workspace_axis`, `layout.mode`, `layout.scrolling.default_extent_fraction` |
| Effects | `screen_effect`, `screen_cast_effect` |

- Settings of a newer Umbriel are in no group, so they are always visible, after the basic ones.

## 4. Behavior
- Dragging snaps to the edges and centers of the other monitors. A dropped monitor moves to the nearest
  place where it touches another and covers none, so the pointer can always cross.
- Dropping writes the position of every monitor that is on, so Umbriel places none by itself.
- Resolution, scale and rotation change the size of the rectangle at once.
- Settings go to the section that already configures the monitor. The identity wins over the connector,
  as in Umbriel. Without one, the connector is used.
- Groups open and close as on the other pages (UI-001). All monitors share them, so choosing another one
  keeps the same groups open. At first all are closed `UNSPECIFIED (OQ-014)`. A search that finds
  "Monitors" shows all settings without headings.
- Changes apply on Save, never as a preview.
- The only monitor that is on cannot be turned off.
- Saving a change to monitors opens a dialog, "Keep these changes?", with a 15-second countdown.
  Keeping them closes it. Undoing them, or not answering in time, restores the previous files, with
  everything else that was part of the same save. Other changes do not ask.
- Escape and clicks beside that dialog are no answer. The countdown does not depend on the window being
  drawn, because a monitor without a picture may stop that.
- Closing the app while the dialog is open restores the previous files. After "Save and close", keeping
  the changes closes the app; undoing them leaves it open and says so.
- If the files cannot be restored, for example because one was changed outside the app, the window stays
  open and says why.
- Without a running compositor, only configured monitors are listed, without the drag space.

## 5. Data and external calls
`umbriel outputs --json` at start, and `umbriel subscribe outputs` while open to update the
arrangement when monitors are connected or removed without losing unsaved changes.

## 6. Acceptance criteria
- [ ] Dragging a monitor and saving writes the new positions.
- [ ] Monitors never overlap and always touch after a drop.
- [ ] No monitor change reaches the compositor before Save.
- [ ] Without an answer within 15 seconds, the previous monitor settings are back.
- [ ] X and Y can be set without a mouse.
- [ ] The basic settings and the groups are shown, and no setting is lost.
- [ ] Choosing another monitor keeps the same groups open.
- [ ] The groups open and close with pointer and keyboard, and lose no edit.

## 7. Dependencies
CFG-001, UI-001, I18N-001.

## 8. Sources
[Outputs](https://docs.noctalia.dev/umbriel/outputs/).
