import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

AbstractButton {
    id: root
    property string symbol
    property string hint
    property bool selected: false
    property bool primary: false
    property bool quiet: false
    property bool alignStart: false
    readonly property var ui: ApplicationWindow.window
    readonly property color ink: primary && ui ? ui.accentInk : selected ? appTheme.accent : appTheme.foreground
    implicitHeight: Math.max(36, contentItem.implicitHeight + 10)
    implicitWidth: text ? contentItem.implicitWidth + 18 : 36
    leftPadding: text ? 10 : 4
    rightPadding: leftPadding
    opacity: enabled ? 1 : 0.48
    hoverEnabled: true
    focusPolicy: Qt.StrongFocus
    Accessible.name: text || hint
    Accessible.checkable: selected
    Accessible.checked: selected
    ToolTip.visible: hint && hovered
    ToolTip.delay: 450
    ToolTip.text: hint
    Keys.onReturnPressed: click()
    background: Rectangle {
        radius: Math.min(7, appTheme.radius)
        color: root.primary ? appTheme.accent : root.selected ? Qt.alpha(appTheme.accent, 0.16)
            : Qt.alpha(appTheme.foreground, root.down ? 0.17 : root.hovered ? 0.1 : root.quiet ? 0 : 0.055)
        border.width: root.visualFocus ? 2 : 1
        border.color: root.visualFocus ? appTheme.accent : root.quiet || root.primary ? "transparent" : root.selected ? appTheme.accent : Qt.alpha(appTheme.foreground, 0.15)
        Behavior on color { enabled: !!root.ui && root.ui.prefs.animations; ColorAnimation { duration: 110 } }
    }
    contentItem: RowLayout {
        spacing: root.text && root.symbol ? 8 : 0
        Item { visible: !root.alignStart; Layout.fillWidth: true; implicitWidth: 0 }
        Loader {
            active: !!root.symbol
            visible: active
            sourceComponent: Glyph {
                name: root.symbol
                ink: root.ink
                filled: root.symbol === "star" && root.selected
                implicitWidth: root.alignStart ? 19 : 17
                implicitHeight: implicitWidth
            }
        }
        Label {
            visible: !!root.text
            text: root.text
            font.weight: root.selected || root.primary ? Font.DemiBold : Font.Medium
            font.pixelSize: root.alignStart ? 14 : 15
            color: root.ink
            horizontalAlignment: root.alignStart ? Text.AlignLeft : Text.AlignHCenter
            wrapMode: Text.Wrap
            Layout.fillWidth: root.alignStart
        }
        Item { visible: !root.alignStart; Layout.fillWidth: true; implicitWidth: 0 }
    }
}
