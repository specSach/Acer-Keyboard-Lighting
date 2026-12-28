pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var controller: ui.backend
    readonly property var cfg: ui.cfg
    readonly property bool manual: cfg.mode === "manual"
    spacing: 14
    KeyboardView {
        visible: page.ui.prefs.keyboard
        tint: page.manual && presets.hoverColor || page.cfg.output_color
        brightness: !page.controller.available || !page.controller.enabled ? 0
            : page.cfg.power.enabled || page.cfg.state.night || page.cfg.state.idle || page.cfg.state.locked || page.cfg.state.sleeping ? page.cfg.effective_brightness : intensity.current
        animate: page.ui.prefs.animations && page.ui.active
    }
    RowLayout {
        spacing: 6
        Repeater {
            model: [qsTr("Manual"), qsTr("Theme"), qsTr("Wallpaper")]
            AppButton {
                required property int index
                required property string modelData
                readonly property string mode: ["manual", "theme", "wallpaper"][index]
                objectName: "mode-" + mode
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                text: modelData
                selected: page.ui.selectedMode === mode
                enabled: page.controller.available
                onClicked: page.ui.chooseMode(mode)
            }
        }
    }
    RowLayout {
        spacing: 9
        Rectangle {
            Layout.preferredWidth: 38
            Layout.preferredHeight: 38
            color: page.cfg.output_color
            radius: Math.min(appTheme.radius, 8)
            border.color: page.ui.edge
        }
        ColumnLayout {
            spacing: 1
            Layout.fillWidth: true
            Label {
                text: page.cfg.output_color.toUpperCase()
                font.family: "Adwaita Mono"
                font.pixelSize: 16
                font.weight: Font.DemiBold
            }
            Label {
                Layout.fillWidth: true
                color: page.ui.muted
                font.pixelSize: 13
                textFormat: Text.PlainText
                wrapMode: Text.Wrap
                text: page.manual ? qsTr("Custom color") : !page.controller.source ? qsTr("No color found. Keeping the last color.")
                    : page.cfg.state.pinned ? qsTr("Pinned to wallpaper")
                    : page.cfg.mode === "theme" ? qsTr("Theme: %1").arg(page.cfg.theme)
                    : page.controller.source === "theme" ? qsTr("No distinct wallpaper color. Using the theme color.")
                    : page.ui.names[page.ui.algorithms.indexOf(page.cfg.algorithm)]
            }
        }
        AppButton { symbol: "copy"; quiet: true; hint: qsTr("Copy HEX"); onClicked: page.ui.copy(page.cfg.output_color) }
        AppButton {
            symbol: "star"
            quiet: true
            selected: page.ui.prefs.favorites.includes(page.cfg.output_color)
            hint: selected ? qsTr("Remove from favorites") : qsTr("Add to favorites")
            onClicked: page.ui.favorite(page.cfg.output_color)
        }
        AppButton {
            objectName: "customColor"
            text: page.width > 410 ? qsTr("Edit color") : ""
            hint: page.manual ? qsTr("Edit color") : qsTr("Switch to Manual to edit the color.")
            symbol: "edit"
            enabled: page.ui.canEdit
            onClicked: page.ui.editColor()
        }
    }
    Swatches {
        id: presets
        visible: page.manual
        colors: ["#376dff", "#00c8ff", "#00ff00", "#ffa400", "#ff3535", "#9254e6", "#ffffff"]
        selected: page.controller.color
        enabled: page.ui.canEdit
        onPicked: hex => page.controller.chooseColor(hex)
    }
    AppButton {
        visible: page.cfg.effect.enabled
        symbol: "spark"
        selected: true
        text: qsTr("Effects") + " · " + qsTr("On")
        hint: qsTr("Effects") + "  Alt+9"
        onClicked: page.ui.section = 8
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Adjuster {
        id: intensity
        objectName: "brightnessSlider"
        title: qsTr("Brightness")
        amount: page.cfg.power.enabled ? page.cfg.effective_brightness : page.controller.brightness
        minimum: page.cfg.power.enabled ? 0 : 1
        enabled: page.ui.ready && !page.cfg.power.enabled
        onEdited: v => page.controller.chooseBrightness(v)
    }
    Label {
        Layout.fillWidth: true
        visible: !page.controller.enabled || page.cfg.power.enabled || page.cfg.state.night || page.cfg.state.idle > 0 || page.cfg.state.locked || page.cfg.state.sleeping
        wrapMode: Text.WordWrap
        color: page.ui.muted
        text: !page.controller.enabled ? qsTr("Your settings will apply when you turn the light on.")
              : page.cfg.state.night || page.cfg.state.idle || page.cfg.state.locked || page.cfg.state.sleeping ? qsTr("Automatic brightness: %1%").arg(page.cfg.effective_brightness)
              : !page.cfg.effective_brightness ? qsTr("Lighting is off because the battery is critical.")
              : qsTr("Brightness is controlled by the active power profile.")
    }
    AppButton {
        visible: !!page.cfg.library.bound
        text: qsTr("Editing theme: %1").arg(page.cfg.library.bound || "")
        symbol: "profiles"
        onClicked: page.ui.section = 5
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    SettingSwitch {
        text: qsTr("Smooth transitions")
        symbol: "wave"
        value: page.cfg.transition.enabled
        enabled: page.ui.ready
        onRequested: state => page.controller.configure("transition " + state)
    }
    SettingSwitch {
        text: qsTr("Power management")
        symbol: "battery"
        value: page.cfg.power.enabled
        enabled: page.ui.ready
        onRequested: state => page.controller.configure("power " + state)
    }
}
