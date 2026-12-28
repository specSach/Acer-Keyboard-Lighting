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
    RowLayout {
        Label { text: qsTr("Off timer"); Layout.fillWidth: true }
        ComboBox {
            model: [qsTr("Cancel"), "15 " + qsTr("min"), "30 " + qsTr("min"), "60 " + qsTr("min"), "120 " + qsTr("min")]
            displayText: qsTr("Set timer")
            onActivated: i => page.ui.backend.transfer("timer", String([0,15,30,60,120][i]))
        }
    }
    SettingSwitch {
        text: qsTr("Limit brightness to the laptop display")
        value: page.rules.panel
        onRequested: state => page.update({panel: state === "on"})
    }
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
        SettingSwitch {
            text: qsTr("Sunset to sunrise")
            value: page.rules.solar
            onRequested: state => page.update({solar: state === "on"})
        }
        Label {
            visible: page.rules.solar
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            color: page.ui.muted
            text: qsTr("Enter coordinates in tenths of a degree. Computed locally. Manual hours apply during polar day and night.")
        }
        Adjuster {
            visible: page.rules.solar
            title: qsTr("Latitude")
            minimum: -900; maximum: 900; suffix: "×0.1°"
            amount: page.rules.latitude
            onEdited: v => page.update({latitude: v})
        }
        Adjuster {
            visible: page.rules.solar
            title: qsTr("Longitude")
            minimum: -1800; maximum: 1800; suffix: "×0.1°"
            amount: page.rules.longitude
            onEdited: v => page.update({longitude: v})
        }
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
            title: qsTr("Twilight")
            minimum: 0; maximum: 120; suffix: qsTr("min")
            amount: page.rules.twilight
            onEdited: v => page.update({twilight: v})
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
    Label { text: qsTr("Scheduled color"); font.bold: true }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("Use a profile’s manual color and brightness cap. The first matching rule wins.")
    }
    readonly property var periods: ui.cfg.library.periods
    readonly property var days: [qsTr("Every day"), qsTr("Weekdays"), qsTr("Weekends")]
    function time(m) { return ("0" + Math.floor(m / 60)).slice(-2) + ":" + ("0" + m % 60).slice(-2); }
    Repeater {
        model: page.periods
        RowLayout {
            required property int index
            required property var modelData
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                textFormat: Text.PlainText
                text: parent.modelData.name + " · " + page.days[parent.modelData.days] + " · "
                    + page.time(parent.modelData.start) + "–" + page.time(parent.modelData.end)
            }
            AppButton {
                symbol: "close"; hint: qsTr("Remove")
                onClicked: page.ui.revise("periods", {value: page.periods.filter((_, i) => i !== parent.index)})
            }
        }
    }
    RowLayout {
        ComboBox {
            id: profiles
            Layout.fillWidth: true; Layout.preferredWidth: 1
            model: Object.keys(page.ui.cfg.library.profiles)
            displayText: count ? currentText : qsTr("Profiles")
        }
        ComboBox { id: daysBox; Layout.fillWidth: true; Layout.preferredWidth: 1; model: page.days }
    }
    RowLayout {
        TimeField { id: fromTime; minutes: 480; onEdited: v => minutes = v }
        TimeField { id: toTime; minutes: 1080; onEdited: v => minutes = v }
        AppButton {
            text: profiles.count ? qsTr("Add rule") : qsTr("Profiles")
            enabled: page.periods.length < 8 && fromTime.minutes !== toTime.minutes
            onClicked: {
                if (!profiles.count) { page.ui.section = 5; return; }
                const rule = {start: fromTime.minutes, end: toTime.minutes, days: daysBox.currentIndex, name: profiles.currentText};
                page.ui.revise("periods", {value: page.periods.concat([rule])});
            }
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
    SettingSwitch {
        text: qsTr("Turn off before shutdown")
        value: page.rules.shutdown
        onRequested: state => page.update({shutdown: state === "on"})
    }
    Repeater {
        model: [qsTr("Login fade"), qsTr("Wake fade")]
        RowLayout {
            required property string modelData
            required property int index
            readonly property string key: index === 0 ? "login_ms" : "wake_ms"
            Label { text: parent.modelData; Layout.fillWidth: true }
            ComboBox {
                enabled: page.ui.cfg.transition.enabled && page.ui.cfg.transition.fade_in && (parent.index === 0 || page.rules.sleep)
                readonly property var durations: [0, 300, 600, 1000, 1500, 2000, 3000]
                model: durations.map(t => t ? t + " " + qsTr("ms") : qsTr("Default"))
                currentIndex: durations.indexOf(page.rules[parent.key])
                onActivated: i => page.update({[parent.key]: durations[i]})
            }
        }
    }
    Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: qsTr("The lowest brightness limit wins. Manual off and critical battery protection take priority.")
    }
}
