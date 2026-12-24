pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var rules: ui.cfg.automation
    enabled: ui.ready
    spacing: 10
    function update(delta) {
        ui.revise("automation", {value: Object.assign({}, rules, delta)});
    }
    component TimeField: TextField {
        required property int minutes
        signal edited(int value)
        Layout.preferredWidth: 86
        horizontalAlignment: Text.AlignHCenter
        selectByMouse: true
        validator: RegularExpressionValidator { regularExpression: /([01]\d|2[0-3]):[0-5]\d/ }
        function display() {
            return ("0" + Math.floor(minutes / 60)).slice(-2) + ":" + ("0" + minutes % 60).slice(-2);
        }
        text: display()
        onEditingFinished: {
            if (acceptableInput) {
                const next = Number(text.slice(0, 2)) * 60 + Number(text.slice(3));
                if (next !== minutes) edited(next);
            }
            text = Qt.binding(display);
        }
        onActiveFocusChanged: if (!activeFocus && !acceptableInput) text = Qt.binding(display)
    }
    Label { text: qsTr("Inactivity"); font.bold: true }
    SettingSwitch {
        text: qsTr("Dim, then turn off when idle")
        value: page.rules.idle
        onRequested: state => page.update({idle: state === "on"})
    }
    ColumnLayout {
        visible: page.rules.idle
        Adjuster {
            title: qsTr("Dim after")
            suffix: qsTr("s")
            minimum: 5
            maximum: page.rules.off_after - 1
            amount: page.rules.dim_after
            onEdited: v => page.update({dim_after: v})
        }
        Adjuster {
            title: qsTr("Idle brightness")
            amount: page.rules.dim_level
            onEdited: v => page.update({dim_level: v})
        }
        Adjuster {
            title: qsTr("Turn off after")
            suffix: qsTr("s")
            minimum: page.rules.dim_after + 1
            maximum: 3600
            amount: page.rules.off_after
            onEdited: v => page.update({off_after: v})
        }
    }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("Both timers start at your last activity. Returning restores the current profile unless you turned the light off.")
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Label { text: qsTr("Night schedule"); font.bold: true }
    SettingSwitch {
        text: qsTr("Limit brightness at night")
        value: page.rules.night
        onRequested: state => page.update({night: state === "on"})
    }
    ColumnLayout {
        visible: page.rules.night
        RowLayout {
            spacing: 10
            Label { text: qsTr("From") }
            TimeField {
                minutes: page.rules.start
                Accessible.name: qsTr("From")
                onEdited: v => page.update({start: v})
            }
            Label { text: qsTr("Until") }
            TimeField {
                minutes: page.rules.end
                Accessible.name: qsTr("Until")
                onEdited: v => page.update({end: v})
            }
        }
        Adjuster {
            title: qsTr("Maximum brightness")
            amount: page.rules.limit
            onEdited: v => page.update({limit: v})
        }
        SettingSwitch {
            text: qsTr("Warmer colors at night")
            value: page.rules.warm
            onRequested: state => page.update({warm: state === "on"})
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Label { text: qsTr("System events"); font.bold: true }
    Label { text: qsTr("Screen lock") }
    GridLayout {
        Layout.fillWidth: true
        columns: page.width < 510 ? 1 : 3
        Repeater {
            model: [qsTr("Follow display"), qsTr("On lock"), qsTr("No change")]
            AppButton {
                required property int index
                required property string modelData
                Layout.fillWidth: true
                text: modelData
                selected: index === (!page.rules.lock ? 2 : page.rules.display ? 0 : 1)
                onClicked: page.update({lock: index !== 2, display: index === 0})
            }
        }
    }
    Label {
        visible: page.rules.lock && page.rules.display
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("Turn off with the last display and restore when a display wakes, even before unlocking.")
    }
    SettingSwitch {
        text: qsTr("Turn off before sleep and restore on wake")
        value: page.rules.sleep
        onRequested: state => page.update({sleep: state === "on"})
    }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("The lowest brightness limit wins. Manual off and critical battery protection take priority.")
    }
}
