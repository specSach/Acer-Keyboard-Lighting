pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var cfg: ui.cfg
    readonly property var saved: cfg.effect
    readonly property var draft: ui.effectDraft || saved
    readonly property var patterns: ["breathing", "gradient", "rainbow", "wallpaper", "aurora", "sunset", "ocean", "candle"]
    readonly property var labels: [qsTr("Breathing"), qsTr("Gradient"), qsTr("Rainbow"), qsTr("Wallpaper"),
                                   qsTr("Aurora"), qsTr("Sunset"), qsTr("Ocean"), qsTr("Candle")]
    readonly property bool wallpaper: draft.pattern === "wallpaper"
    readonly property var samples: wallpaper ? JSON.parse(ui.backend.samples).colors : ({})
    readonly property var preview: JSON.parse(ui.backend.effectFrames(ui.backend.details,
        JSON.stringify(draft), JSON.stringify(ui.algorithms.map(key => samples[key]).filter(Boolean))))
    readonly property bool usable: preview.frames.length > 0 && !(wallpaper && ui.backend.analyzing)
    property int frame: 0
    property double start: 0
    spacing: 10
    function edit(delta) {
        ui.effectDraft = Object.assign({}, draft, delta);
        if (wallpaper) ui.requestPreview();
    }
    function add(hex) {
        if (draft.colors.length < 10 && !draft.colors.includes(hex))
            edit({colors: draft.colors.concat([hex])});
    }
    onPreviewChanged: {
        frame = 0;
        start = Date.now();
    }
    onVisibleChanged: if (!visible) demo.stop()
    Connections {
        target: page.ui
        function onActiveChanged() { if (!page.ui.active) demo.stop(); }
    }
    Timer {
        id: demo
        interval: page.usable ? Math.round(page.draft.seconds * 1000 / page.preview.frames.length) : 200
        repeat: true
        onTriggered: {
            const elapsed = Date.now() - page.start;
            if (!page.usable || elapsed >= page.draft.seconds * 1000 || elapsed < 0) {
                stop();
                return;
            }
            page.frame = Math.floor(elapsed / interval);
        }
        onRunningChanged: {
            page.frame = 0;
            page.start = Date.now();
        }
    }
    component Note: Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        font.pixelSize: 14
    }
    KeyboardView {
        visible: page.ui.prefs.keyboard || demo.running
        tint: page.preview.frames[page.frame] || page.cfg.output_color
        brightness: 100
        animate: false
    }
    RowLayout {
        visible: page.usable
        spacing: 0
        Repeater {
            model: page.preview.colors
            Rectangle {
                required property string modelData
                color: modelData
                Layout.fillWidth: true
                implicitHeight: 7
            }
        }
    }
    GridLayout {
        columns: page.width < 478 ? 2 : 4
        columnSpacing: 7
        rowSpacing: 7
        Repeater {
            model: page.labels
            AppButton {
                required property int index
                required property string modelData
                objectName: "pattern-" + page.patterns[index]
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: modelData
                selected: page.patterns[index] === page.draft.pattern
                onClicked: page.edit({pattern: page.patterns[index]})
            }
        }
    }
    RowLayout {
        spacing: 7
        AppButton {
            objectName: "previewEffect"
            Layout.fillWidth: true
            symbol: demo.running ? "close" : "play"
            text: demo.running ? qsTr("Stop preview") : qsTr("On screen")
            enabled: page.usable
            onClicked: demo.running ? demo.stop() : demo.start()
        }
        AppButton {
            objectName: "applyEffect"
            Layout.fillWidth: true
            primary: true
            enabled: page.ui.ready && page.usable && (!page.saved.enabled || !!page.ui.effectDraft)
            text: page.saved.enabled ? qsTr("Apply") : qsTr("Start effect")
            onClicked: {
                demo.stop();
                page.ui.revise("effect", {value: Object.assign({}, page.draft, {enabled: true})});
            }
        }
        AppButton {
            visible: page.saved.enabled
            symbol: "close"
            text: page.width < 455 ? "" : qsTr("Stop effect")
            hint: qsTr("Stop effect")
            enabled: page.ui.ready
            onClicked: {
                demo.stop();
                page.ui.backend.configure("effect off");
            }
        }
    }
    Note {
        text: !page.usable ? (page.ui.backend.analyzing ? qsTr("Analyzing…") : qsTr("No wallpaper palette available."))
              : !page.saved.enabled ? qsTr("Preview one cycle on screen before starting the effect.")
              : !page.cfg.effective_brightness || page.cfg.state.effect_paused || !page.cfg.effect_supply || page.cfg.active_power === "critical"
              ? qsTr("Effect paused by lighting, idle or power settings.")
              : qsTr("Selected effect: %1").arg(page.labels[page.patterns.indexOf(page.saved.pattern)])
    }
    ColumnLayout {
        visible: page.draft.pattern === "gradient"
        Layout.fillWidth: true
        Label { text: qsTr("Gradient colors"); font.bold: true }
        Note { text: qsTr("Choose 2–10 colors in order. Click a color to remove it.") }
        Swatches {
            colors: page.draft.colors
            onPicked: hex => {
                if (colors.length > 2) page.edit({colors: colors.filter((c,i) => i !== colors.indexOf(hex))});
                else page.ui.notify(qsTr("Add a third color before removing one."));
            }
        }
        RowLayout {
            TextField {
                id: hexInput
                Layout.fillWidth: true
                Layout.minimumWidth: 84
                placeholderText: "#RRGGBB"
                Accessible.name: qsTr("Gradient colors")
                maximumLength: 7
                validator: RegularExpressionValidator { regularExpression: /#?[a-fA-F0-9]{6}/ }
                readonly property string hex: "#" + text.replace("#","").toLowerCase()
                onAccepted: if (addHex.enabled) addHex.click()
            }
            AppButton {
                id: addHex
                text: qsTr("Add color")
                enabled: hexInput.acceptableInput && hexInput.hex !== "#000000"
                         && page.draft.colors.length < 10 && !page.draft.colors.includes(hexInput.hex)
                onClicked: { page.add(hexInput.hex); hexInput.clear(); }
            }
        }
        Swatches {
            visible: colors.length > 0
            colors: page.ui.prefs.favorites.filter(c => !page.draft.colors.includes(c))
            enabled: page.draft.colors.length < 10
            onPicked: hex => page.add(hex)
        }
        AppButton {
            visible: page.ui.studio.colors.length >= 2
            text: qsTr("Use studio palette")
            onClicked: page.edit({colors: Array.from(page.ui.studio.colors)})
        }
    }
    Adjuster {
        title: qsTr("Cycle length")
        minimum: 5
        maximum: 120
        suffix: qsTr("s")
        amount: page.draft.seconds
        onEdited: v => page.edit({seconds: v})
    }
    Adjuster {
        visible: page.draft.pattern === "breathing"
        title: qsTr("Minimum brightness")
        maximum: page.draft.maximum - 1
        amount: page.draft.minimum
        onEdited: v => page.edit({minimum: v})
    }
    Adjuster {
        title: qsTr("Brightness cap")
        minimum: 2
        amount: page.draft.maximum
        onEdited: v => page.edit({maximum: v, minimum: Math.min(page.draft.minimum, v - 1)})
    }
    RowLayout {
        Repeater {
            model: [qsTr("Eco"), qsTr("Adaptive"), qsTr("Smooth")]
            AppButton {
                required property int index
                required property string modelData
                readonly property string rate: ["eco", "adaptive", "smooth"][index]
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: modelData
                selected: page.draft.rate === rate
                onClicked: page.edit({rate})
            }
        }
    }
    SettingSwitch {
        text: qsTr("Allow effects on battery")
        value: page.draft.battery
        onRequested: state => page.edit({battery: state === "on"})
    }
    Note { text: qsTr("Effects pause on idle, display off, sleep and critical battery. The active brightness limit always wins.") }
    AppButton {
        visible: !!page.ui.effectDraft
        text: qsTr("Discard changes")
        onClicked: {
            page.ui.effectDraft = null;
            page.ui.requestPreview();
        }
    }
}
