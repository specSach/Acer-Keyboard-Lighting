import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AbstractButton {
    id: root
    required property bool value
    property string symbol
    property bool highlight: false
    signal requested(string state)
    readonly property var ui: ApplicationWindow.window
    implicitHeight: Math.max(36, contentItem.implicitHeight + 6)
    implicitWidth: contentItem.implicitWidth
    Layout.fillWidth: true
    opacity: enabled ? 1 : 0.55
    Accessible.role: Accessible.CheckBox
    Accessible.checkable: true
    Accessible.checked: value
    focusPolicy: Qt.StrongFocus
    hoverEnabled: true
    onClicked: requested(value ? "off" : "on")
    Keys.onReturnPressed: click()
    contentItem: RowLayout {
        spacing: 10
        Loader {
            active: !!root.symbol
            visible: active
            sourceComponent: Glyph { name: root.symbol; ink: root.ui.muted }
        }
        Label {
            Layout.fillWidth: true
            text: root.text
            font.weight: Font.Medium
            color: root.highlight ? root.ui.accent : appTheme.foreground
            wrapMode: Text.WordWrap
        }
        Rectangle {
            implicitWidth: 38
            implicitHeight: 22
            radius: 11
            color: root.value ? appTheme.accent : Qt.alpha(appTheme.foreground, root.hovered ? 0.35 : 0.23)
            Rectangle {
                x: root.value ? 19 : 3
                y: 3
                width: 16
                height: 16
                radius: 8
                color: root.value ? root.ui.accentInk : appTheme.foreground
                Behavior on x { enabled: root.ui.prefs.animations; NumberAnimation { duration: 130; easing.type: Easing.OutCubic } }
            }
            Rectangle {
                anchors.fill: parent
                anchors.margins: -3
                radius: 14
                color: "transparent"
                border.color: appTheme.accent
                visible: root.visualFocus
            }
        }
    }
}
