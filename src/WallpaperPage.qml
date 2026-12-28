pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var controller: ui.backend
    readonly property var samples: JSON.parse(controller.samples)
    readonly property var cfg: ui.cfg
    readonly property var adjust: cfg.correction
    readonly property string pin: cfg.library.pins[cfg.wallpaper_key] || ""
    property string chosen
    function correct(delta) {
        ui.revise("correction", {value: Object.assign({}, adjust, delta)});
    }
    function selectArea(delta) {
        ui.revise("wallpaper", {value: Object.assign({}, cfg.wallpaper, delta)});
    }
    onPinChanged: chosen = ""
    readonly property var descriptions: [
        qsTr("The most common colorful hue."),
        qsTr("Favors vivid areas over neutral backgrounds."),
        qsTr("Blends all pixels, including the background."),
        qsTr("Softens the vibrant shade."),
        qsTr("Favors deep, saturated colors."),
        qsTr("The hue opposite the vibrant shade.")
    ]
    property int hovered: -1
    readonly property int index: hovered >= 0 ? hovered : ui.algorithms.indexOf(ui.selectedAlgorithm)
    readonly property string hex: samples.colors[ui.algorithms[index]] || ""
    spacing: 12
    RowLayout {
        spacing: 16
        Image {
            Layout.preferredWidth: Math.round(page.width * 0.48)
            Layout.preferredHeight: Math.round(page.width * 0.27)
            fillMode: Image.PreserveAspectFit
            source: page.samples.thumbnail || ""
            visible: status === Image.Ready
            asynchronous: true
            cache: false
        }
        ColumnLayout {
            spacing: 6
            Layout.fillWidth: true
            Label {
                textFormat: Text.PlainText
                text: page.samples.file || qsTr("Wallpaper")
                elide: Text.ElideMiddle
                Layout.fillWidth: true
                font.bold: true
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: page.ui.muted
                text: page.controller.analyzing ? qsTr("Analyzing…")
                    : !page.samples.colors.vibrant ? qsTr("No distinct color. Theme or last color will be used.")
                    : page.pin ? qsTr("Pinned to wallpaper") : page.controller.mode === "wallpaper" ? qsTr("Choose the color to apply.") : qsTr("Used in Wallpaper mode.")
            }
            AppButton {
                symbol: "refresh"
                text: qsTr("Reanalyze")
                enabled: !page.controller.analyzing && !page.controller.busy
                onClicked: page.controller.analyze(true)
            }
        }
    }
    RowLayout {
        visible: !!page.hex
        spacing: 0
        Repeater {
            model: page.ui.algorithms
            Rectangle {
                required property string modelData
                Layout.fillWidth: true
                implicitHeight: 8
                color: page.samples.colors[modelData] || "transparent"
            }
        }
    }
    RowLayout {
        spacing: 4
        Repeater {
            model: [qsTr("Whole"), qsTr("Top"), qsTr("Center"), qsTr("Bottom")]
            AppButton {
                required property string modelData
                required property int index
                readonly property string region: ["full","top","center","bottom"][index]
                text: modelData
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                selected: page.cfg.wallpaper.region === region
                enabled: page.ui.ready && !page.controller.analyzing
                onClicked: page.selectArea({region})
            }
        }
    }
    GridLayout {
        columns: page.width < 465 ? 1 : 2
        columnSpacing: 9
        rowSpacing: 9
        Repeater {
            model: page.ui.algorithms
            AppButton {
                id: algo
                required property int index
                required property string modelData
                readonly property string hex: page.samples.colors[modelData] || ""
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Layout.preferredHeight: 66
                text: page.ui.names[index]
                selected: page.ui.selectedAlgorithm === modelData
                enabled: page.controller.available && !page.controller.analyzing && !page.pin
                Accessible.description: page.descriptions[index]
                onHoveredChanged: page.hovered = hovered ? index : -1
                onVisualFocusChanged: page.hovered = visualFocus ? index : -1
                onClicked: page.ui.chooseAlgorithm(modelData)
                contentItem: RowLayout {
                    spacing: 10
                    Rectangle {
                        implicitWidth: 31
                        implicitHeight: 31
                        radius: Math.min(7, appTheme.radius)
                        color: algo.hex || "transparent"
                        border.color: page.ui.edge
                    }
                    ColumnLayout {
                        Layout.fillWidth: true
                        spacing: 1
                        Label { Layout.fillWidth: true; text: algo.text; font.weight: Font.Medium; wrapMode: Text.Wrap }
                        Label { text: algo.hex.toUpperCase() || "—"; color: page.ui.muted; font.family: "Adwaita Mono"; font.pixelSize: 13 }
                    }
                    Glyph { visible: algo.selected; name: "check"; ink: page.ui.accent }
                }
            }
        }
    }
    RowLayout {
        visible: !!page.hex
        spacing: 10
        Rectangle {
            implicitWidth: 34
            implicitHeight: 34
            radius: 17
            color: page.hex || "transparent"
        }
        Label {
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            text: page.descriptions[page.index]
            color: page.ui.muted
        }
        AppButton {
            symbol: "copy"
            hint: qsTr("Copy HEX")
            onClicked: page.ui.copy(page.hex)
        }
        AppButton {
            symbol: "star"
            selected: page.ui.prefs.favorites.includes(page.hex)
            hint: selected ? qsTr("Remove from favorites") : qsTr("Add to favorites")
            onClicked: page.ui.favorite(page.hex)
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    AppButton {
        text: qsTr("Preview on keyboard")
        symbol: "keyboard"
        checkable: true
        id: showKeyboard
        selected: checked
    }
    Loader {
        Layout.fillWidth: true
        active: showKeyboard.checked
        sourceComponent: KeyboardView {
            tint: page.pin || page.hex || page.cfg.output_color
            brightness: page.cfg.effective_brightness || 100
            animate: false
        }
    }
    Label {
        visible: page.ui.prefs.favorites.length > 0 || !!page.cfg.wallpaper.prefer
        text: qsTr("Preferred shade for Vibrant")
        font.bold: true
    }
    Swatches {
        visible: colors.length > 0
        colors: page.ui.prefs.favorites
        selected: page.cfg.wallpaper.prefer || ""
        onPicked: hex => page.selectArea({prefer: hex === selected ? null : hex})
    }
    AppButton {
        visible: !!page.cfg.wallpaper.prefer
        text: qsTr("Clear preference")
        onClicked: page.selectArea({prefer: null})
    }
    Label { text: qsTr("Wallpaper override"); font.bold: true }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: page.pin ? qsTr("Pinned: %1. Unpin to use the algorithm.").arg(page.pin.toUpperCase())
              : qsTr("Choose a favorite to use only for this wallpaper. Add favorites with the star.")
    }
    Swatches {
        visible: colors.length > 0
        colors: page.ui.prefs.favorites
        selected: page.chosen
        onPicked: hex => page.chosen = hex
    }
    AppButton {
        text: page.pin ? qsTr("Unpin") : qsTr("Pin favorite")
        enabled: page.ui.ready && !!page.cfg.wallpaper_key && (!!page.pin || page.ui.prefs.favorites.includes(page.chosen))
        onClicked: {
            if (page.pin) page.ui.revise("unpin", {key: page.cfg.wallpaper_key});
            else page.ui.revise("pin", {key: page.cfg.wallpaper_key, color: page.chosen});
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    ComboBox {
        id: pinned
        Layout.fillWidth: true
        visible: count > 0
        model: Object.keys(page.cfg.library.pins)
        Accessible.name: qsTr("Wallpaper override")
    }
    RowLayout {
        visible: pinned.count > 0
        Rectangle { implicitWidth: 28; implicitHeight: 28; radius: 14; color: page.cfg.library.pins[pinned.currentText] || "transparent" }
        AppButton {
            text: qsTr("Pin favorite")
            enabled: page.ui.ready && page.ui.prefs.favorites.includes(page.chosen)
            onClicked: page.ui.revise("pin", {key:pinned.currentText,color:page.chosen})
        }
        AppButton { text: qsTr("Unpin"); onClicked: page.ui.revise("unpin", {key:pinned.currentText}) }
    }
    Label { text: qsTr("Automatic color correction"); font.bold: true }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("Applies to theme and wallpaper colors, except pinned favorites.")
    }
    ColumnLayout {
        enabled: page.ui.ready
        Adjuster {
            title: qsTr("Saturation")
            minimum: 0
            maximum: 200
            amount: page.adjust.saturation
            onEdited: v => page.correct({saturation: v})
        }
        Adjuster {
            title: qsTr("Minimum saturation")
            minimum: 0
            amount: page.adjust.minimum
            onEdited: v => page.correct({minimum: v})
        }
        Adjuster {
            title: qsTr("Intensity")
            amount: page.adjust.intensity
            onEdited: v => page.correct({intensity: v})
        }
        Adjuster {
            title: qsTr("Cool / warm")
            minimum: -100
            amount: page.adjust.temperature
            onEdited: v => page.correct({temperature: v})
        }
        AppButton {
            text: qsTr("Restore defaults")
            onClicked: page.correct({saturation: 100, minimum: 0, intensity: 100, temperature: 0})
        }
    }
}
