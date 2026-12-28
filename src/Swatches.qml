pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: root
    required property var colors
    property string selected
    property string hoverColor
    signal picked(string hex)
    property bool reorder: false
    signal moved(int from, int to)
    Layout.fillWidth: true
    spacing: 5
    Repeater {
        model: root.colors
        AbstractButton {
            id: dot
            required property int index
            required property string modelData
            readonly property color tint: modelData
            Layout.preferredWidth: 32
            Layout.maximumWidth: 42
            Layout.fillWidth: true
            Layout.preferredHeight: 32
            Accessible.name: modelData.toUpperCase()
            ToolTip.visible: hovered
            ToolTip.text: Accessible.name
            hoverEnabled: true
            onHoveredChanged: root.hoverColor = hovered ? modelData : ""
            onClicked: root.picked(modelData)
            DragHandler {
                id: drag
                enabled: root.reorder
                target: null
                yAxis.enabled: false
                onActiveChanged: {
                    if (active) return;
                    const dest = Math.max(0, Math.min(root.colors.length - 1,
                        dot.index + Math.round(activeTranslation.x / (dot.width + root.spacing))));
                    if (dest !== dot.index) root.moved(dot.index, dest);
                }
            }
            z: drag.active ? 2 : 0
            transform: Translate { x: drag.active ? drag.activeTranslation.x : 0 }
            Keys.onReturnPressed: click()
            background: Rectangle {
                radius: 16
                width: Math.min(dot.width, 32)
                anchors.horizontalCenter: parent.horizontalCenter
                color: dot.tint
                border.width: dot.hovered || dot.visualFocus ? 2 : 1
                border.color: dot.hovered || dot.visualFocus ? appTheme.foreground : Qt.alpha(appTheme.foreground, 0.23)
                Glyph {
                    anchors.centerIn: parent
                    visible: root.selected.toLowerCase() === dot.modelData
                    name: "check"
                    ink: dot.tint.hslLightness > 0.6 ? "#111111" : "white"
                }
            }
        }
    }
    Item { Layout.fillWidth: true }
}
