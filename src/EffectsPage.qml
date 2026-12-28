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
    readonly property var patterns: ["breathing", "gradient", "rainbow", "wallpaper", "aurora", "sunset", "ocean", "candle",
                                     "cyberpunk", "sakura", "forest", "arctic", "neon", "lava", "space"]
    readonly property var labels: [qsTr("Breathing"), qsTr("Gradient"), qsTr("Rainbow"), qsTr("Wallpaper"),
                                   qsTr("Aurora"), qsTr("Sunset"), qsTr("Ocean"), qsTr("Candle"),
                                   qsTr("Cyberpunk"), qsTr("Sakura"), qsTr("Forest"), qsTr("Arctic"),
                                   qsTr("Neon"), qsTr("Lava"), qsTr("Space")]
    property int stopIndex: 0
    readonly property int index: Math.min(stopIndex, draft.colors.length - 1)
    readonly property color anchorColor: draft.colors[index]
    function generate(kind) {
        const hue = kind === 4 ? Math.random() : Math.max(0, anchorColor.hsvHue);
        const offsets = [[0, 0.08, 0.16], [0, 0.5], [0, 1/3, 2/3], [0, 0.15, 0.32, 0.5], [0, 0.09, 0.42, 0.55]][kind];
        replaceStops(offsets.map(h => String(Qt.hsva((hue + h) % 1, kind === 3 ? 0.33 : 0.82, 1, 1))));
    }
    function replaceStops(colors) {
        stopIndex = 0;
        edit({colors, weights: Array(10).fill(1)});
    }
    function moveStop(from, to) {
        const colors = draft.colors.slice(), weights = draft.weights.slice();
        const removed = colors.splice(from, 1)[0], weight = weights.splice(from, 1)[0];
        if (to < 0) weights.push(1);
        else {
            colors.splice(to, 0, removed);
            weights.splice(to, 0, weight);
        }
        stopIndex = Math.max(0, to);
        edit({colors, weights});
    }
    readonly property bool wallpaper: draft.pattern === "wallpaper"
    readonly property var samples: wallpaper ? JSON.parse(ui.backend.samples).gradient || [] : []
    readonly property var preview: JSON.parse(ui.backend.effectFrames(ui.backend.details,
        JSON.stringify(draft), JSON.stringify(samples)))
    readonly property bool usable: preview.count > 0 && !(wallpaper && ui.backend.analyzing)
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
        interval: page.usable ? Math.round(page.draft.seconds * 1000 / page.preview.count) : 200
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
        tint: page.frame && page.usable ? page.ui.backend.previewFrame(page.frame)
                                        : (page.preview.first || page.cfg.output_color)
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
        AppButton {
            Layout.fillWidth: true
            Layout.preferredWidth: 1
            symbol: "spark"
            text: qsTr("Random")
            hint: qsTr("Random harmony")
            onClicked: { page.edit({pattern:"gradient"}); page.generate(4); }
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
            enabled: page.ui.ready && page.usable && (!page.saved.enabled || !!page.ui.effectDraft || page.cfg.effect_failed)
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
              : page.cfg.effect_failed ? qsTr("Effect stopped unexpectedly. Check diagnostics and press Apply to retry.")
              : !page.cfg.effective_brightness || page.cfg.state.effect_paused || !page.cfg.effect_supply || page.cfg.active_power === "critical"
              ? qsTr("Effect paused by lighting, idle or power settings.")
              : qsTr("Selected effect: %1").arg(page.labels[page.patterns.indexOf(page.saved.pattern)])
    }
    ColumnLayout {
        visible: page.draft.pattern === "gradient"
        Layout.fillWidth: true
        Label { text: qsTr("Gradient colors"); font.bold: true }
        Note { text: qsTr("Drag colors to reorder. Select a color to adjust the duration of its transition.") }
        RowLayout {
            Layout.fillWidth: true
            spacing: 0
            Repeater {
                model: page.draft.colors.length - Number(page.draft.bounce)
                Rectangle {
                    id: segment
                    required property int index
                    Layout.fillWidth: true
                    Layout.preferredWidth: page.draft.weights[index]
                    implicitHeight: 20
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop { position: 0; color: page.draft.colors[segment.index] || "transparent" }
                        GradientStop { position: 1; color: page.draft.colors[(segment.index + 1) % page.draft.colors.length] }
                    }
                }
            }
        }
        Swatches {
            colors: page.draft.colors
            selected: page.draft.colors[page.index]
            reorder: true
            onMoved: (from, to) => page.moveStop(from, to)
            onPicked: hex => page.stopIndex = colors.indexOf(hex)
        }
        RowLayout {
            AppButton { text: "←"; enabled: page.index > 0; onClicked: page.moveStop(page.index, page.index - 1) }
            AppButton { text: "→"; enabled: page.index + 1 < page.draft.colors.length; onClicked: page.moveStop(page.index, page.index + 1) }
            AppButton { text: qsTr("Remove"); enabled: page.draft.colors.length > 2; onClicked: page.moveStop(page.index, -1) }
            Label { text: String(page.anchorColor).toUpperCase(); color: page.ui.muted }
        }
        Adjuster {
            title: qsTr("Segment weight")
            suffix: "×"
            maximum: 10
            enabled: !page.draft.bounce || page.index + 1 < page.draft.colors.length
            amount: page.draft.weights[page.index]
            onEdited: v => {
                const weights = page.draft.weights.slice();
                weights[page.index] = v;
                page.edit({weights});
            }
        }
        ComboBox {
            Layout.fillWidth: true
            model: [qsTr("Analogous"), qsTr("Complementary"), qsTr("Triad"), qsTr("Pastel"), qsTr("Random harmony")]
            displayText: qsTr("Generate palette")
            onActivated: index => page.generate(index)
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
            onClicked: page.replaceStops(Array.from(page.ui.studio.colors))
        }
        RowLayout {
            TextField {
                id: paletteName
                Layout.fillWidth: true
                placeholderText: qsTr("Palette name")
                maximumLength: 24
                onAccepted: if (save.enabled) save.click()
            }
            AppButton {
                id: save
                text: qsTr("Save")
                enabled: !!paletteName.text.trim() && savedPalettes.count < 24 && !(paletteName.text.trim() in page.ui.prefs.palettes)
                onClicked: {
                    page.ui.updatePrefs({palettes: Object.assign({}, page.ui.prefs.palettes, {[paletteName.text.trim()]:page.draft.colors})});
                    paletteName.clear();
                }
            }
        }
        RowLayout {
            visible: savedPalettes.count > 0
            ComboBox {
                id: savedPalettes
                Layout.fillWidth: true
                model: Object.keys(page.ui.prefs.palettes)
                onActivated: i => page.replaceStops(page.ui.prefs.palettes[model[i]])
            }
            AppButton {
                text: qsTr("Remove")
                onClicked: {
                    const palettes = Object.assign({}, page.ui.prefs.palettes);
                    delete palettes[savedPalettes.currentText];
                    page.ui.updatePrefs({palettes});
                }
            }
        }
    }
    RowLayout {
        visible: page.draft.pattern !== "breathing"
        AppButton { Layout.fillWidth: true; text: qsTr("Reverse"); selected: page.draft.reverse; onClicked: page.edit({reverse: !selected}) }
        AppButton { Layout.fillWidth: true; text: qsTr("Back and forth"); selected: page.draft.bounce; onClicked: page.edit({bounce: !selected}) }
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
    SettingSwitch {
        visible: page.draft.battery
        text: qsTr("Eco on battery, pause at low charge")
        value: page.draft.conserve
        onRequested: state => page.edit({conserve: state === "on"})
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
