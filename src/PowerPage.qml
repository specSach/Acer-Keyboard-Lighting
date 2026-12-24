pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var cfg: ui.cfg
    readonly property var policy: cfg.power
    readonly property var low: policy.low
    readonly property var critical: policy.critical
    readonly property var tiers: ({manual: qsTr("Manual"), ac: qsTr("Plugged in"), battery: qsTr("On battery"),
                                   low: qsTr("Low battery"), critical: qsTr("Critical battery")})
    spacing: 9
    function set(command) { ui.backend.configure("power " + command); }
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: summary.implicitHeight + 28
        radius: appTheme.radius
        color: page.ui.panel
        ColumnLayout {
            id: summary
            anchors.fill: parent
            anchors.margins: 14
            spacing: 9
            RowLayout {
                Glyph { name: page.cfg.power_source === "ac" ? "plug" : "battery"; ink: page.ui.accent }
                Label {
                    Layout.fillWidth: true
                    text: page.cfg.power_source ? page.tiers[page.cfg.power_source] : qsTr("Power data unavailable. Check UPower.")
                    font.bold: true
                    wrapMode: Text.Wrap
                }
                Label { text: page.cfg.power_source ? qsTr("%1%").arg(page.cfg.battery_percent) : "—" }
            }
            Rectangle {
                visible: !!page.cfg.power_source
                color: page.ui.edge
                Layout.fillWidth: true
                implicitHeight: 5
                Rectangle { height: parent.height; width: parent.width * page.cfg.battery_percent / 100; color: page.ui.accent }
            }
            Label {
                Layout.fillWidth: true
                wrapMode: Text.Wrap
                color: page.ui.muted
                text: page.cfg.enabled && !page.cfg.effective_brightness && page.cfg.active_power === "critical" && page.critical.action === "off" ? qsTr("Lighting is off because the battery is critical.")
                    : qsTr("%1 · light %2%").arg(page.tiers[page.cfg.active_power]).arg(page.cfg.effective_brightness)
            }
        }
    }
    SettingSwitch {
        text: qsTr("Power management")
        value: page.policy.enabled
        enabled: page.ui.ready
        onRequested: state => page.set(state)
    }
    Adjuster {
        title: page.tiers.ac
        highlight: page.cfg.active_power === "ac"
        amount: page.policy.ac_brightness
        enabled: page.ui.ready
        onEdited: v => page.set("ac " + v)
    }
    Adjuster {
        title: page.tiers.battery
        highlight: page.cfg.active_power === "battery"
        amount: page.policy.battery_brightness
        enabled: page.ui.ready
        onEdited: v => page.set("battery " + v)
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    SettingSwitch {
        text: page.tiers.low
        highlight: page.cfg.active_power === "low"
        value: page.low.enabled
        enabled: page.ui.ready
        onRequested: state => page.set("low " + state)
    }
    Adjuster {
        title: qsTr("Battery threshold")
        minimum: page.critical.enabled && page.low.enabled ? Math.max(5, page.critical.threshold + 1) : 5
        maximum: 90
        amount: page.low.threshold
        enabled: page.ui.ready
        onEdited: v => page.set("low " + v + " " + page.low.brightness)
    }
    Adjuster {
        title: qsTr("Brightness")
        amount: page.low.brightness
        enabled: page.ui.ready && page.low.enabled
        onEdited: v => page.set("low " + page.low.threshold + " " + v)
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    SettingSwitch {
        text: page.tiers.critical
        highlight: page.cfg.active_power === "critical"
        value: page.critical.enabled
        enabled: page.ui.ready
        onRequested: state => page.set("critical " + state)
    }
    Adjuster {
        title: qsTr("Battery threshold")
        maximum: page.low.enabled && page.critical.enabled ? Math.min(50, page.low.threshold - 1) : 50
        amount: page.critical.threshold
        enabled: page.ui.ready
        onEdited: v => page.set("critical " + v + " " + (page.critical.action === "off" ? "off" : page.critical.brightness))
    }
    RowLayout {
        enabled: page.ui.ready && page.critical.enabled
        Repeater {
            model: [qsTr("Turn off"), qsTr("Dim")]
            AppButton {
                required property int index
                required property string modelData
                text: modelData
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                selected: page.critical.action === (index ? "dim" : "off")
                onClicked: page.set("critical " + page.critical.threshold + " " + (index ? page.critical.brightness : "off"))
            }
        }
    }
    Adjuster {
        visible: page.critical.action === "dim"
        title: qsTr("Brightness")
        amount: page.critical.brightness
        enabled: page.ui.ready && page.critical.enabled
        onEdited: v => page.set("critical " + page.critical.threshold + " " + v)
    }
    AppButton {
        text: qsTr("Restore defaults")
        quiet: true
        enabled: page.ui.ready
        onClicked: page.ui.ask("power")
    }
}
