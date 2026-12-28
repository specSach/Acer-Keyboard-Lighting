pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Controls.Material
import QtQuick.Layouts
import Acer.Keyboard

ApplicationWindow {
    id: win
    title: qsTr("Keyboard lighting")
    minimumWidth: 380
    minimumHeight: 390
    visible: true
    width: 852
    height: 688
    color: appTheme.background
    font.family: "Adwaita Sans"
    font.pixelSize: 15
    Material.theme: appTheme.light ? Material.Light : Material.Dark
    Material.background: color
    Material.foreground: appTheme.foreground
    Material.accent: appTheme.accent
    Material.roundedScale: appTheme.radius
    readonly property alias backend: controller
    readonly property var studio: paletteStudio
    property string studioColor
    readonly property var cfg: JSON.parse(controller.details)
    readonly property var prefs: JSON.parse(controller.preferences)
    readonly property bool compact: width < 735 || height < 600
    readonly property bool ready: controller.available && !controller.busy && !selection.running
    readonly property string selectedMode: selection.mode || selection.applyingMode || controller.mode
    readonly property string selectedAlgorithm: selection.algorithm || selection.applyingAlgorithm || cfg.algorithm
    readonly property bool canEdit: ready && selectedMode === "manual" && controller.mode === "manual"
    property var editor: null
    readonly property bool dialogOpen: !!editor || help.visible || confirm.visible
    readonly property bool keys: !dialogOpen && !(activeFocusItem instanceof TextInput)
    readonly property color panel: Qt.tint(color, Qt.alpha(appTheme.foreground, 0.055))
    readonly property color edge: Qt.alpha(appTheme.foreground, 0.15)
    readonly property color muted: Qt.tint(color, Qt.alpha(appTheme.foreground, 0.75))
    readonly property color accent: appTheme.accent
    readonly property color accentInk: 0.299 * accent.r + 0.587 * accent.g + 0.114 * accent.b > 0.55 ? "#11131a" : "white"
    readonly property var names: [qsTr("Dominant"), qsTr("Vibrant"), qsTr("Average"), qsTr("Muted"), qsTr("Dark vibrant"), qsTr("Complementary")]
    readonly property var algorithms: ["dominant", "vibrant", "average", "muted", "dark-vibrant", "complementary"]
    readonly property var titles: [qsTr("Lighting"), qsTr("Wallpaper"), qsTr("Transitions"), qsTr("Power"), qsTr("Settings"), qsTr("Profiles"), qsTr("Automation"), qsTr("Palette studio"), qsTr("Effects")]
    readonly property var symbols: ["sun", "image", "wave", "battery", "settings", "profiles", "clock", "palette", "spark"]
    property var effectDraft: null
    property int section: 0
    property string message
    property string operation
    property string importPath
    property string fileAction
    property bool staleWallpaper: true
    Component.onCompleted: {
        appLocale.select(prefs.language);
        if (controller.notice === "interface-error")
            notify(qsTr("Check acer-kbd/interface.json and its permissions."));
        width = Math.min(Screen.width, prefs.remember ? prefs.width : 852);
        height = Math.min(Screen.height, prefs.remember ? prefs.height : 688);
        if (!controller.available) controller.refresh();
    }
    onClosing: event => {
        if (controller.busy || selection.running || dialogOpen) {
            event.accepted = false;
            return;
        }
        if (prefs.remember && visibility === Window.Windowed && (width !== prefs.width || height !== prefs.height))
            updatePrefs({width, height});
    }
    onPrefsChanged: if (prefs && prefs.language) appLocale.select(prefs.language)
    onSectionChanged: {
        viewport.contentY = 0;
        // Keep keyboard masks through a burst of navigation.
        const keyboardPages = (1 << 0) | (1 << 2) | (1 << 7) | (1 << 8);
        releasePages.retained = (releasePages.retained & keyboardPages) | (1 << section);
        releasePages.restart();
        if (staleWallpaper) requestPreview();
        if (prefs.animations && active) reveal.restart();
    }
    onActiveFocusItemChanged: {
        if (!activeFocusItem || dialogOpen || !activeFocusItem.visible || activeFocusItem.height >= viewport.height) return;
        let parent = activeFocusItem.parent;
        while (parent && parent !== pages) parent = parent.parent;
        if (!parent) return;
        const y = activeFocusItem.mapToItem(pages, 0, 0).y;
        if (y < viewport.contentY) viewport.contentY = Math.max(0, y - 6);
        else if (y + activeFocusItem.height > viewport.contentY + viewport.height)
            viewport.contentY = Math.min(viewport.contentHeight - viewport.height, y + activeFocusItem.height + 6 - viewport.height);
    }
    function updatePrefs(delta) {
        controller.customize(JSON.stringify(Object.assign({}, prefs, delta)));
    }
    // Coalesce rapid source changes before touching the firmware or decoding
    // a wallpaper. Cross-category edits keep their original order.
    function chooseMode(mode) {
        if (selection.algorithm) selection.commit();
        selection.mode = mode;
        selection.restart();
    }
    function chooseAlgorithm(algorithm) {
        if (selection.mode) selection.commit();
        selection.algorithm = algorithm;
        selection.restart();
    }
    Timer {
        id: selection
        interval: 120
        property string mode
        property string algorithm
        property string applyingMode
        property string applyingAlgorithm
        function commit() {
            stop();
            if (mode && (controller.busy || mode !== controller.mode)) {
                applyingMode = mode;
                controller.chooseMode(mode);
            }
            if (algorithm && (controller.busy || algorithm !== win.cfg.algorithm)) {
                applyingAlgorithm = algorithm;
                controller.configure("algorithm " + algorithm);
            }
            mode = "";
            algorithm = "";
        }
        onTriggered: commit()
    }
    function favorite(hex) {
        const list = prefs.favorites.slice();
        const i = list.indexOf(hex.toLowerCase());
        if (i !== -1) list.splice(i, 1);
        else if (list.length < 10) list.unshift(hex.toLowerCase());
        else {
            notify(qsTr("Remove a favorite to add another color."));
            return;
        }
        updatePrefs({favorites: list});
    }
    function copy(hex) {
        appLocale.copy(hex.toUpperCase());
        notify(qsTr("HEX copied"));
    }
    function notify(text) {
        message = text;
        clearMessage.restart();
    }
    function editColor() {
        if (!canEdit || editor) return;
        releaseEditor.stop();
        editor = releaseEditor.cached || editorFactory.createObject(win.contentItem);
        releaseEditor.cached = null;
        editor.start(controller.color);
    }
    Timer {
        id: releaseEditor
        property var cached: null
        interval: 3000
        onTriggered: {
            if (cached) cached.destroy();
            cached = null;
        }
    }
    function revise(op, data) {
        if (ready) controller.revise(JSON.stringify(Object.assign({op}, data)));
    }
    onCanEditChanged: if (!canEdit && editor) editor.close()
    function ask(action) {
        operation = action;
        confirm.open();
    }
    function chooseFile(action, title) {
        fileAction = action;
        filePicker.choose(action.startsWith("export"), title);
    }
    function errorText(code) {
        switch (code) {
        case "black": return qsTr("Use the power switch to turn the light off.");
        case "invalid-input": return qsTr("Check the values and battery thresholds.");
        case "invalid-profile": return qsTr("Check the saved settings in acer-kbd/profile.json.");
        case "monitor-unavailable": return qsTr("Could not start or stop the power monitor. Retry.");
        case "missing-driver": return qsTr("The acpi_call driver could not be loaded.");
        case "unsupported-machine":
        case "unsupported-firmware": return qsTr("This laptop or BIOS version has not been verified.");
        case "controller-busy":
        case "timeout": return qsTr("The controller did not reply in time. Try again.");
        case "brightness-mismatch": return qsTr("The controller did not confirm the power state.");
        case "permission-denied":
        case "unavailable": return qsTr("Keyboard access is unavailable. Open the app from the local desktop.");
        case "save-failed": return qsTr("The light was updated, but the preference could not be saved.");
        default: return qsTr("The keyboard did not accept the command.");
        }
    }
    Timer { id: clearMessage; interval: 3800; onTriggered: win.message = "" }
    Controller {
        id: controller
        powerDetails: win.section === 3 || win.section === 8
        onPowerDetailsChanged: if (powerDetails) reload()
        onBusyChanged: if (!busy) Qt.callLater(() => {
            if (!controller.busy) {
                selection.applyingMode = "";
                selection.applyingAlgorithm = "";
            }
        })
        onNoticeChanged: {
            if (notice === "loaded") {
                win.effectDraft = null;
                win.notify(qsTr("Settings applied"));
            }
            if (notice === "edit-error") win.notify(qsTr("Check the values, name or current wallpaper."));
            if (notice === "profile-error") win.notify(qsTr("Check the profile name, values and limit of 32 profiles. Existing names cannot be overwritten."));
            if (notice === "exported") win.notify(qsTr("Settings exported"));
            if (notice === "interface-error") win.notify(qsTr("Check acer-kbd/interface.json and its permissions."));
            if (notice === "file-error") win.notify(qsTr("Check the backup format, .json extension and file permissions."));
        }
    }
    function requestPreview() {
        const needsColors = section === 1 || (section === 8 && (effectDraft || cfg.effect).pattern === "wallpaper");
        if (visible && visibility !== Window.Minimized && needsColors && staleWallpaper) {
            staleWallpaper = false;
            controller.analyze(false);
        }
    }
    onVisibilityChanged: if (win.visible && win.visibility !== Window.Minimized) Qt.callLater(requestPreview)
    onActiveChanged: if (win.active) Qt.callLater(controller.reload)
    Connections {
        target: appTheme
        function onProfileChanged() { if (win.active) Qt.callLater(controller.reload); }
        function onWallpaperChanged() {
            win.staleWallpaper = true;
            win.requestPreview();
        }
    }
    Connections {
        target: supplyEvents
        function onChanged() {
            if (win.active && (controller.powerDetails || win.cfg.power.enabled))
                Qt.callLater(controller.reload);
        }
    }
    Connections {
        target: paletteStudio
        function onChanged() { win.studioColor = paletteStudio.colors[0] || ""; }
    }
    Connections {
        target: filePicker
        function onFailed() { win.notify(qsTr("Could not open the system file chooser.")); }
        function onSelected(save, file) {
            if (win.fileAction === "studio") {
                paletteStudio.load(file);
            } else if (controller.busy) {
                win.notify(qsTr("The controller is busy. Try again."));
            } else if (save) controller.transfer(win.fileAction, file);
            else {
                win.importPath = file;
                win.ask(win.fileAction);
            }
        }
    }
    Shortcut { sequence: "Alt+1"; enabled: !win.dialogOpen; onActivated: win.section = 0 }
    Shortcut { sequence: "Alt+2"; enabled: !win.dialogOpen; onActivated: win.section = 1 }
    Shortcut { sequence: "Alt+3"; enabled: !win.dialogOpen; onActivated: win.section = 2 }
    Shortcut { sequence: "Alt+4"; enabled: !win.dialogOpen; onActivated: win.section = 3 }
    Shortcut { sequence: "Alt+5"; enabled: !win.dialogOpen; onActivated: win.section = 4 }
    Shortcut { sequence: "Alt+6"; enabled: !win.dialogOpen; onActivated: win.section = 5 }
    Shortcut { sequence: "Alt+7"; enabled: !win.dialogOpen; onActivated: win.section = 6 }
    Shortcut { sequence: "Alt+8"; enabled: !win.dialogOpen; onActivated: win.section = 7 }
    Shortcut { sequence: "Alt+9"; enabled: !win.dialogOpen; onActivated: win.section = 8 }
    Shortcut { sequence: "1"; enabled: win.keys && controller.available; onActivated: win.chooseMode("manual") }
    Shortcut { sequence: "2"; enabled: win.keys && controller.available; onActivated: win.chooseMode("theme") }
    Shortcut { sequence: "3"; enabled: win.keys && controller.available; onActivated: win.chooseMode("wallpaper") }
    Shortcut { sequence: "C"; enabled: win.keys && win.canEdit; onActivated: win.editColor() }
    Shortcut { sequence: "?"; enabled: win.keys; onActivated: help.open() }
    Shortcut { sequences: ["Q", StandardKey.Quit]; enabled: win.keys; onActivated: win.close() }
    Shortcut { sequence: "Ctrl+Space"; enabled: !win.dialogOpen && win.ready; onActivated: controller.setPower(!controller.enabled) }
    Component {
        id: editorFactory
        ColorEditor {
            id: popup
            ui: win
            onClosed: {
                win.editor = null;
                releaseEditor.cached = popup;
                releaseEditor.restart();
            }
        }
    }
    component Sheet: Popup {
        anchors.centerIn: parent
        modal: true
        focus: true
        Overlay.modal: Rectangle { color: "#99060a13" }
        width: Math.min(win.width - 26, 434)
        padding: 21
        background: Rectangle { color: win.color; radius: appTheme.radius; border.color: win.edge }
    }
    Sheet {
        id: help
        contentItem: ColumnLayout {
            spacing: 12
            Label { text: qsTr("Keyboard shortcuts"); font.bold: true; font.pixelSize: 19 }
            Repeater {
                model: [qsTr("Manual / Theme / Wallpaper"), qsTr("Switch sections"), qsTr("Toggle lighting"),
                        qsTr("Edit color"), qsTr("Move between controls"), qsTr("Adjust the slider"), qsTr("Keyboard shortcuts"), qsTr("Quit")]
                RowLayout {
                    required property int index
                    required property string modelData
                    Label { text: parent.modelData; Layout.fillWidth: true; wrapMode: Text.Wrap }
                    Label { color: win.accent; text: ["1 / 2 / 3", "Alt + 1…9", "Ctrl + Space", "C", "Tab", "← / →", "?", "Q"][parent.index] }
                }
            }
            AppButton { text: qsTr("Close"); Layout.alignment: Qt.AlignRight; onClicked: help.close() }
        }
    }
    Sheet {
        id: confirm
        closePolicy: Popup.CloseOnEscape
        contentItem: ColumnLayout {
            spacing: 18
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                text: win.operation === "import-profile" ? qsTr("Add this profile without applying it?")
                    : win.operation === "import" ? qsTr("Replace lighting, automation, profiles, preferences and colors with this backup?")
                    : win.operation === "reset" ? qsTr("Reset lighting, automation and preferences and delete all profiles, links and saved colors?")
                    : win.operation === "power" ? qsTr("Reset power profiles and disable power management?")
                    : qsTr("Reset transition settings?")
            }
            RowLayout {
                Layout.alignment: Qt.AlignRight
                AppButton { text: qsTr("Cancel"); onClicked: confirm.close() }
                AppButton {
                    text: win.operation.startsWith("import") ? qsTr("Import") : qsTr("Reset")
                    primary: true
                    enabled: win.ready
                    onClicked: {
                        confirm.close();
                        if (["power", "transition"].includes(win.operation)) controller.configure(win.operation + " reset");
                        else controller.transfer(win.operation, win.importPath);
                    }
                }
            }
        }
    }
    component Navigation: AppButton {
        required property int index
        text: win.compact ? "" : win.titles[index]
        hint: win.titles[index] + "  Alt+" + (index + 1)
        symbol: win.symbols[index]
        selected: win.section === index
        quiet: true
        alignStart: !win.compact
        Layout.fillWidth: true
        Layout.preferredWidth: win.compact ? 30 : 179
        Layout.preferredHeight: win.compact ? 38 : 44
        onClicked: win.section = index
    }
    RowLayout {
        anchors.fill: parent
        spacing: 0
        Rectangle {
            Layout.preferredWidth: 207
            Layout.fillHeight: true
            visible: !win.compact
            color: Qt.tint(win.color, Qt.alpha("#000000", appTheme.light ? 0.045 : 0.21))
            ColumnLayout {
                anchors.fill: parent
                anchors.margins: 14
                spacing: 6
                RowLayout {
                    Layout.leftMargin: 7
                    Layout.topMargin: 10
                    Layout.bottomMargin: 22
                    spacing: 11
                    Glyph { name: "keyboard"; ink: win.accent; implicitWidth: 34; implicitHeight: 34 }
                    Label { text: "Keyboard\nLighting"; font.pixelSize: 17; font.bold: true; lineHeight: 0.93 }
                }
                Repeater { model: 4; Navigation {} }
                Navigation { index: 5 }
                Navigation { index: 6 }
                Navigation { index: 7 }
                Navigation { index: 8 }
                Item { Layout.fillHeight: true }
                Navigation { index: 4 }
                Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: win.edge }
                AppButton {
                    Layout.fillWidth: true
                    text: qsTr("Shortcuts")
                    alignStart: true
                    quiet: true
                    symbol: "help"
                    onClicked: help.open()
                }
            }
        }
        ColumnLayout {
            Layout.fillWidth: true
            Layout.fillHeight: true
            Layout.leftMargin: win.compact ? 16 : 27
            Layout.rightMargin: win.compact ? 16 : 27
            Layout.topMargin: win.compact ? 13 : 20
            Layout.bottomMargin: 10
            spacing: 12
            RowLayout {
                Layout.fillWidth: true
                Layout.leftMargin: 5
                Layout.rightMargin: 5
                ColumnLayout {
                    spacing: 1
                    Label { text: win.titles[win.section]; font.pixelSize: win.compact ? 22 : 25; font.bold: true }
                    Label { text: "Acer Aspire A715-59G"; color: win.muted; font.pixelSize: 13 }
                }
                Item { Layout.fillWidth: true }
                SettingSwitch {
                    objectName: "powerSwitch"
                    Layout.fillWidth: false
                    Accessible.name: qsTr("Keyboard lighting")
                    text: !controller.available ? "—" : controller.enabled ? qsTr("On") : qsTr("Off")
                    value: controller.enabled
                    enabled: controller.available && !selection.running && (!controller.busy || controller.enabled)
                    onRequested: state => controller.setPower(state === "on")
                }
            }
            RowLayout {
                visible: win.compact
                spacing: 2
                Repeater { model: win.titles.length; Navigation {} }
                AppButton { symbol: "help"; quiet: true; hint: qsTr("Keyboard shortcuts"); onClicked: help.open() }
            }
            Flickable {
                id: viewport
                Layout.fillWidth: true
                Layout.fillHeight: true
                clip: true
                boundsBehavior: Flickable.StopAtBounds
                contentWidth: width
                contentHeight: pages.implicitHeight + 8
                ScrollBar.vertical: ScrollBar { width: 7 }
                NumberAnimation { id: reveal; target: pages; property: "opacity"; from: 0.6; to: 1; duration: 150 }
                ColumnLayout {
                    id: pages
                    y: 4
                    width: Math.min(viewport.width - 10, 800)
                    x: (viewport.width - width) / 2
                    // Keep pages only during a burst of navigation. A single
                    // quiet-period timer releases all inactive components.
                    Timer {
                        id: releasePages
                        property int retained: 1
                        interval: 900
                        onTriggered: retained = 1 << win.section
                    }
                    Repeater {
                        model: win.titles.length
                        Loader {
                            required property int index
                            Layout.fillWidth: true
                            visible: index === win.section
                            active: (releasePages.retained & (1 << index)) !== 0
                            sourceComponent: [lighting, wallpaper, curvesPage, power, settings, profiles, automation, studioPage, effectsPage][index]
                        }
                    }
                    Component { id: lighting; LightingPage { ui: win } }
                    Component { id: wallpaper; WallpaperPage { ui: win } }
                    Component { id: curvesPage; TransitionsPage { ui: win } }
                    Component { id: power; PowerPage { ui: win } }
                    Component { id: settings; SettingsPage { ui: win } }
                    Component { id: profiles; ProfilesPage { ui: win } }
                    Component { id: automation; AutomationPage { ui: win } }
                    Component { id: studioPage; StudioPage { ui: win } }
                    Component { id: effectsPage; EffectsPage { ui: win } }
                }
            }
            Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: win.edge }
            RowLayout {
                Layout.fillWidth: true
                spacing: 10
                Rectangle {
                    implicitWidth: 8
                    implicitHeight: 8
                    radius: 4
                    color: controller.statusCode || !controller.available ? win.muted : win.accent
                }
                Label {
                    Layout.fillWidth: true
                    font.pixelSize: 13
                    color: win.muted
                    textFormat: Text.PlainText
                    wrapMode: Text.Wrap
                    text: controller.busy ? qsTr("Updating…") : win.message || (controller.statusCode ? win.errorText(controller.statusCode)
                          : win.cfg.power.enabled && (!supplyEvents.connected || !win.cfg.power_source) ? qsTr("Power data unavailable. Check UPower.")
                          : win.cfg.theme ? qsTr("Theme: %1").arg(win.cfg.theme) : qsTr("Keyboard lighting"))
                }
                AppButton {
                    symbol: "refresh"
                    quiet: true
                    text: !controller.available ? qsTr("Retry") : win.compact ? "" : qsTr("Reapply")
                    hint: qsTr("Apply the saved lighting again")
                    enabled: !controller.busy
                    onClicked: controller.refresh()
                }
            }
        }
    }
}
