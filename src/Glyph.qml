import QtQuick
import QtQuick.Shapes
import "icons.js" as Icons

Item {
    id: icon
    property string name
    property color ink: appTheme.foreground
    property bool filled: false
    implicitWidth: 20
    implicitHeight: 20
    Shape {
        width: 24
        height: 24
        transformOrigin: Item.TopLeft
        scale: icon.width / 24
        layer.enabled: GraphicsInfo.api === GraphicsInfo.Software
        ShapePath {
            strokeColor: icon.ink
            fillColor: icon.filled ? icon.ink : "transparent"
            strokeWidth: 1.8
            capStyle: ShapePath.RoundCap
            joinStyle: ShapePath.RoundJoin
            PathSvg { path: Icons.paths[icon.name] || "" }
        }
    }
}
