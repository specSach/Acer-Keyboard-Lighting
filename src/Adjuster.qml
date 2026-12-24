import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

RowLayout {
    id: root
    required property int amount
    required property string title
    property int minimum: 1
    property int maximum: 100
    property string suffix: "%"
    property bool highlight: false
    readonly property int current: Math.round(track.value)
    readonly property var ui: ApplicationWindow.window
    signal edited(int next)
    Layout.fillWidth: true
    spacing: 12
    opacity: enabled ? 1 : 0.55
    Label {
        Layout.preferredWidth: root.ui.width < 475 ? 120 : 150
        text: root.title
        color: root.highlight ? root.ui.accent : appTheme.foreground
        font.weight: root.highlight ? Font.Bold : Font.Medium
        wrapMode: Text.WordWrap
    }
    Slider {
        id: track
        Layout.fillWidth: true
        implicitHeight: 38
        leftPadding: 0
        rightPadding: 0
        Accessible.name: root.title
        from: root.minimum
        to: root.maximum
        stepSize: 1
        snapMode: Slider.SnapAlways
        value: root.amount
        onPressedChanged: if (!pressed) commit()
        onMoved: if (!pressed) settle.restart()
        function commit() {
            if (enabled && !pressed && root.current !== root.amount)
                root.edited(root.current);
        }
        Timer { id: settle; interval: 160; onTriggered: track.commit() }
        Connections {
            target: root.ui.backend
            function onBusyChanged() {
                if (!root.ui.backend.busy && !track.pressed)
                    track.value = Qt.binding(() => root.amount);
            }
        }
        background: Rectangle {
            x: track.leftPadding
            y: (track.height - height) / 2
            width: track.availableWidth
            height: 6
            radius: Math.min(3, appTheme.radius)
            color: Qt.alpha(appTheme.foreground, 0.17)
            Rectangle {
                width: track.visualPosition * parent.width
                height: parent.height
                radius: parent.radius
                color: appTheme.accent
            }
        }
        handle: Rectangle {
            x: track.visualPosition * (track.availableWidth - width)
            y: (track.height - height) / 2
            implicitWidth: 18
            implicitHeight: 18
            radius: 9
            color: appTheme.accent
            border.width: track.visualFocus || track.pressed ? 3 : 1
            border.color: track.visualFocus ? appTheme.foreground : appTheme.background
        }
    }
    RowLayout {
        spacing: 5
        TextField {
            id: number
            Layout.preferredWidth: root.maximum > 100 ? 64 : 52
            Layout.preferredHeight: 33
            leftPadding: 3
            rightPadding: 3
            topPadding: 2
            bottomPadding: 2
            topInset: 0
            bottomInset: 0
            horizontalAlignment: Text.AlignHCenter
            verticalAlignment: Text.AlignVCenter
            Accessible.name: root.title
            validator: IntValidator { bottom: root.minimum; top: root.maximum }
            selectByMouse: true
            text: String(root.current)
            onActiveFocusChanged: {
                if (activeFocus) selectAll();
                else if (!acceptableInput) text = Qt.binding(() => String(root.current));
            }
            onEditingFinished: {
                if (acceptableInput && Number(text) !== root.amount)
                    root.edited(Number(text));
                text = Qt.binding(() => String(root.current));
            }
            Keys.onEscapePressed: {
                text = Qt.binding(() => String(root.current));
                track.forceActiveFocus();
            }
            background: Rectangle {
                color: root.ui.panel
                border.color: number.activeFocus ? appTheme.accent : root.ui.edge
                radius: Math.min(5, appTheme.radius)
            }
        }
        Label { text: root.suffix; color: root.ui.muted }
    }
}
