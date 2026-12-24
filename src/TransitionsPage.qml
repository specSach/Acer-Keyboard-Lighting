pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var effects: ui.cfg.transition
    readonly property color original: ui.cfg.output_color
    Connections {
        target: page.ui
        function onActiveChanged() { if (!page.ui.active) demo.stop(); }
    }
    readonly property color peak: original.r > original.b ? "#2080ff" : "#ff7620"
    property real progress: 0
    readonly property real t: progress > 1 ? progress - 1 : progress
    readonly property real curve: effects.easing === "linear" ? t : effects.easing === "ease-out"
        ? 1 - Math.pow(1 - t, 3) : t * t * (3 - 2 * t)
    readonly property real mix: progress > 1 ? 1 - curve : curve
    spacing: 14
    onVisibleChanged: if (!visible) demo.stop()
    NumberAnimation {
        id: demo
        target: page
        property: "progress"
        from: 0
        to: 2
        duration: page.effects.duration_ms * 2
        onStopped: page.progress = 0
    }
    KeyboardView {
        visible: page.ui.prefs.keyboard || demo.running
        tint: Qt.tint(page.original, Qt.alpha(page.peak, page.mix))
        brightness: page.ui.cfg.effective_brightness || (demo.running ? 100 : 0)
        animate: false
    }
    SettingSwitch {
        text: qsTr("Smooth transitions")
        enabled: page.ui.ready
        value: page.effects.enabled
        onRequested: state => page.ui.backend.configure("transition " + state)
    }
    Adjuster {
        title: qsTr("Duration")
        minimum: 300
        maximum: 3000
        suffix: qsTr("ms")
        amount: page.effects.duration_ms
        enabled: page.ui.ready && !demo.running
        onEdited: v => page.ui.backend.configure("transition duration " + v)
    }
    RowLayout {
        Repeater {
            model: [qsTr("Linear"), qsTr("Ease in-out"), qsTr("Ease out")]
            AppButton {
                required property int index
                required property string modelData
                readonly property string key: ["linear", "ease-in-out", "ease-out"][index]
                text: modelData
                selected: page.effects.easing === key
                Layout.fillWidth: true
                Layout.fillHeight: true
                Layout.preferredWidth: 1
                enabled: page.ui.ready && !demo.running
                onClicked: page.ui.backend.configure("transition easing " + key)
            }
        }
    }
    ColumnLayout {
        enabled: page.ui.ready && page.effects.enabled && !demo.running
        SettingSwitch {
            text: qsTr("Fade in")
            value: page.effects.fade_in
            onRequested: state => page.ui.backend.configure("transition in " + state)
        }
        SettingSwitch {
            text: qsTr("Fade out")
            value: page.effects.fade_out
            onRequested: state => page.ui.backend.configure("transition out " + state)
        }
        SettingSwitch {
            text: qsTr("Use the same duration")
            value: page.effects.shared
            onRequested: state => page.ui.backend.configure("transition shared " + state)
        }
        Adjuster {
            visible: !page.effects.shared && page.effects.fade_in
            title: qsTr("Fade in")
            minimum: 300
            maximum: 3000
            suffix: qsTr("ms")
            amount: page.effects.in_ms
            onEdited: v => page.ui.backend.configure("transition in-ms " + v)
        }
        Adjuster {
            visible: !page.effects.shared && page.effects.fade_out
            title: qsTr("Fade out")
            minimum: 300
            maximum: 3000
            suffix: qsTr("ms")
            amount: page.effects.out_ms
            onEdited: v => page.ui.backend.configure("transition out-ms " + v)
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("Preview on screen or test on the keyboard. Both return to the original color.")
    }
    GridLayout {
        columns: page.width < 460 ? 1 : 2
        AppButton {
            objectName: "screenPreview"
            text: qsTr("On screen")
            primary: true
            symbol: "play"
            enabled: !demo.running && !page.ui.backend.busy
            onClicked: demo.restart()
        }
        AppButton {
            text: qsTr("Test on keyboard")
            symbol: "keyboard"
            enabled: page.ui.ready && page.ui.cfg.effective_brightness > 0 && !demo.running
            onClicked: page.ui.backend.configure("transition preview")
        }
    }
    AppButton {
        text: qsTr("Test off and on")
        enabled: page.ui.ready && page.ui.cfg.effective_brightness > 0 && !demo.running
        onClicked: page.ui.backend.configure("test-power")
    }
    AppButton {
        text: qsTr("Restore defaults")
        quiet: true
        enabled: page.ui.ready && !demo.running
        onClicked: page.ui.ask("transition")
    }
}
