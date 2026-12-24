import QtQuick
import QtQuick.Layouts

Rectangle {
    id: board
    required property color tint
    required property int brightness
    property bool animate: true
    property color light: tint
    property real level: brightness / 100
    Layout.fillWidth: true
    Layout.preferredHeight: Math.min(203, Math.round(width * 0.31) + 22)
    radius: appTheme.radius
    color: Qt.tint("#101119", Qt.alpha(light, 0.045 * level))
    Accessible.role: Accessible.Graphic
    Accessible.name: qsTr("Keyboard preview · %1 · %2%").arg(String(tint).toUpperCase()).arg(brightness)
    Behavior on light { enabled: board.animate; ColorAnimation { duration: 180 } }
    Behavior on level { enabled: board.animate; NumberAnimation { duration: 100 } }
    // The light is one scene-graph rectangle under a static key mask.
    // Only geometry changes require re-rasterizing outlines and lettering.
    function invalidate() {
        if (visible && !paint.running) paint.start();
    }
    onVisibleChanged: if (visible && (keys.width !== keys.drawnWidth || keys.height !== keys.drawnHeight)) invalidate()
    Timer {
        id: paint
        interval: 32
        onTriggered: if (board.visible) keys.requestPaint()
    }
    Rectangle {
        anchors.fill: keys
        color: Qt.tint("#444550", Qt.alpha(board.light, board.level))
    }
    Canvas {
        id: keys
        property int drawnWidth: 0
        property int drawnHeight: 0
        anchors.centerIn: parent
        width: Math.floor(Math.min(parent.width - 22, height * 3.32))
        height: Math.floor(parent.height - 20)
        onWidthChanged: board.invalidate()
        onHeightChanged: board.invalidate()
        readonly property var rows: [
            "Esc F1 F2 F3 F4 F5 F6 F7 F8 F9 F10 F11 F12 Ins Del",
            "` 1 2 3 4 5 6 7 8 9 0 - = ⌫:2",
            "Tab:1.5 Q W E R T Y U I O P [ ] \\:1.5",
            "Caps:1.8 A S D F G H J K L ; ' Enter:2.2",
            "Shift:2.3 Z X C V B N M , . / Shift:2.7",
            "Ctrl:1.25 Fn ◇ Alt _:4.75 Alt Ctrl ← ↑ ↓ →"
        ]
        readonly property var pad: ["Home End Pg↑ Pg↓", "Num / * −", "7 8 9 +", "4 5 6", "1 2 3 ↵", "0:2 ."]
        onPaint: {
            if (!board.visible || width < 100 || height < 30) return;
            drawnWidth = width;
            drawnHeight = height;
            const ctx = getContext("2d");
            ctx.reset();
            const unit = width / 20;
            const step = height / 6.4;
            const gap = Math.max(2, unit * 0.14);
            ctx.fillStyle = "#101119";
            ctx.fillRect(0, 0, Math.ceil(width), Math.ceil(height));
            ctx.globalCompositeOperation = "destination-out";
            ctx.textAlign = "center";
            ctx.textBaseline = "middle";
            for (let r = 0; r < 6; ++r) {
                for (let p = 0; p < 2; ++p) {
                    let x = unit * (p ? 15.58 : 0.36);
                    const y = step * (r + 0.26);
                    for (const spec of (p ? pad : rows)[r].split(" ")) {
                        const [name, span] = spec.split(":");
                        const w = unit * Number(span || 1) - gap;
                        const h = step * (p && (name === "+" || name === "↵") ? 2 : r ? 1 : 0.8) - gap;
                        ctx.beginPath();
                        ctx.roundedRect(x + gap/2, y + gap/2, w, h, 3, 3);
                        ctx.fillStyle = "rgba(0,0,0,0.12)";
                        ctx.fill();
                        ctx.lineWidth = gap * 0.75;
                        ctx.strokeStyle = "rgba(0,0,0,0.16)";
                        ctx.stroke();
                        ctx.lineWidth = Math.max(0.8, unit/26);
                        ctx.strokeStyle = "black";
                        ctx.stroke();
                        ctx.fillStyle = "black";
                        if (name === "_") {
                            ctx.fillRect(x + w * 0.37, y + h * 0.72, w * 0.26, 1);
                        } else if (unit >= 14 || name.length === 1) {
                            ctx.font = Math.max(3, Math.round(unit * (r && name.length === 1 ? 0.4 : 0.3))) + "px sans-serif";
                            ctx.fillText(name, x + (w+gap)/2, y + (h+gap)/2 + 0.5);
                        }
                        x += w + gap;
                    }
                }
            }
        }
    }
}
