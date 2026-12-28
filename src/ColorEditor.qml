pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

Popup {
    id: editor
    required property var ui
    property color draft: "#ffffff"
    property real hue: 0
    property real saturation: 0
    property real level: 1
    readonly property string hex: String(draft).toLowerCase()
    readonly property bool valid: hex !== "#000000" && hexField.acceptableInput && red.acceptableInput && green.acceptableInput && blue.acceptableInput
    readonly property string hoverHex: favorites.hoverColor || recent.hoverColor
    anchors.centerIn: parent
    width: Math.min(502, ui.width - 22)
    height: Math.min(content.implicitHeight + 86, ui.height - 22)
    padding: 18
    focus: true
    modal: true
    closePolicy: Popup.CloseOnEscape
    Overlay.modal: Rectangle {
        color: "#99060a13"
    }
    background: Rectangle {
        color: editor.ui.color
        radius: appTheme.radius
        border.color: editor.ui.edge
    }
    function start(value) {
        setColor(value);
        scroll.contentY = 0;
        open();
    }
    function setColor(value, except) {
        draft = value;
        if (draft.hsvHue >= 0)
            hue = draft.hsvHue;
        saturation = draft.hsvSaturation;
        level = draft.hsvValue;
        sync(except);
    }
    // Approximate black-body white on an RGB keyboard, not a sensor reading.
    function white(kelvin) {
        const t = kelvin / 100;
        const clamp = x => Math.max(0, Math.min(1, x / 255));
        const r = t <= 66 ? 255 : 329.6987 * Math.pow(t - 60, -0.1332);
        const g = t <= 66 ? 99.4708 * Math.log(t) - 161.1196 : 288.1222 * Math.pow(t - 60, -0.0755);
        const b = t >= 66 ? 255 : 138.5177 * Math.log(t - 10) - 305.0448;
        return Qt.rgba(clamp(r), clamp(g), clamp(b), 1);
    }
    function sync(except) {
        if (except !== hexField)
            hexField.text = hex.toUpperCase();
        if (except !== red)
            red.text = String(Math.round(draft.r * 255));
        if (except !== green)
            green.text = String(Math.round(draft.g * 255));
        if (except !== blue)
            blue.text = String(Math.round(draft.b * 255));
    }
    function updateHSV(h, s, v) {
        hue = Math.max(0, Math.min(1, h));
        saturation = Math.max(0, Math.min(1, s));
        level = Math.max(0, Math.min(1, v));
        draft = Qt.hsva(hue, saturation, level, 1);
        sync(null);
    }
    component Field: TextField {
        Layout.fillWidth: true
        Layout.preferredHeight: 34
        leftPadding: 4
        rightPadding: 4
        topPadding: 2
        bottomPadding: 2
        topInset: 0
        bottomInset: 0
        selectByMouse: true
        horizontalAlignment: Text.AlignHCenter
        verticalAlignment: Text.AlignVCenter
        background: Rectangle {
            color: editor.ui.panel
            radius: Math.min(5, appTheme.radius)
            border.color: parent.activeFocus ? appTheme.accent : editor.ui.edge
        }
    }
    component Channel: Field {
        id: channel
        Layout.preferredWidth: 1
        validator: IntValidator {
            bottom: 0
            top: 255
        }
        onTextEdited: {
            if (red.acceptableInput && green.acceptableInput && blue.acceptableInput)
                editor.setColor(Qt.rgba(+red.text / 255, +green.text / 255, +blue.text / 255, 1), channel);
        }
    }
    contentItem: ColumnLayout {
        spacing: 10
        Flickable {
            id: scroll
            Layout.fillWidth: true
            Layout.fillHeight: true
            clip: true
            contentWidth: width
            contentHeight: content.implicitHeight
            boundsBehavior: Flickable.StopAtBounds
            ScrollBar.vertical: ScrollBar {
                width: 6
            }
            ColumnLayout {
                id: content
                width: scroll.width - 6
                spacing: 9
                RowLayout {
                    Label {
                        text: qsTr("Custom color")
                        font.bold: true
                        font.pixelSize: 19
                        Layout.fillWidth: true
                    }
                    AppButton {
                        symbol: "picker"
                        hint: qsTr("Pick a screen color")
                        onClicked: appLocale.pick()
                    }
                    AppButton {
                        symbol: "close"
                        hint: qsTr("Close")
                        quiet: true
                        onClicked: editor.close()
                    }
                }
                KeyboardView {
                    visible: editor.ui.prefs.keyboard
                    Layout.preferredHeight: editor.ui.height < 550 ? 74 : 112
                    tint: editor.hoverHex || editor.draft
                    brightness: editor.ui.cfg.effective_brightness || 100
                    animate: false
                }
                Rectangle {
                    id: plane
                    Layout.fillWidth: true
                    Layout.preferredHeight: editor.ui.height < 550 ? 88 : 118
                    clip: true
                    gradient: Gradient {
                        orientation: Gradient.Horizontal
                        GradientStop {
                            position: 0
                            color: "white"
                        }
                        GradientStop {
                            position: 1
                            color: Qt.hsva(editor.hue, 1, 1, 1)
                        }
                    }
                    Rectangle {
                        anchors.fill: parent
                        gradient: Gradient {
                            GradientStop {
                                position: 0
                                color: "#00000000"
                            }
                            GradientStop {
                                position: 1
                                color: "black"
                            }
                        }
                    }
                    Rectangle {
                        width: 15
                        height: 15
                        radius: 8
                        color: "transparent"
                        border.color: "white"
                        border.width: 2
                        x: Math.max(0, Math.min(plane.width - width, editor.saturation * plane.width - width / 2))
                        y: Math.max(0, Math.min(plane.height - height, (1 - editor.level) * plane.height - height / 2))
                        Rectangle {
                            anchors.fill: parent
                            radius: 8
                            color: "transparent"
                            border.color: "#90000000"
                        }
                    }
                    MouseArea {
                        anchors.fill: parent
                        preventStealing: true
                        onPressed: mouse => editor.updateHSV(editor.hue, mouse.x / width, 1 - mouse.y / height)
                        onPositionChanged: mouse => {
                            if (pressed)
                                editor.updateHSV(editor.hue, mouse.x / width, 1 - mouse.y / height);
                        }
                    }
                }
                Slider {
                    id: hueBar
                    Layout.fillWidth: true
                    Layout.preferredHeight: 24
                    padding: 0
                    value: editor.hue
                    stepSize: 1 / 360
                    Accessible.name: qsTr("Hue")
                    onMoved: editor.updateHSV(value, editor.saturation, editor.level)
                    background: Rectangle {
                        y: 5
                        height: 14
                        gradient: Gradient {
                            orientation: Gradient.Horizontal
                            GradientStop {
                                position: 0
                                color: "#ff0000"
                            }
                            GradientStop {
                                position: 1 / 6
                                color: "#ffff00"
                            }
                            GradientStop {
                                position: 2 / 6
                                color: "#00ff00"
                            }
                            GradientStop {
                                position: 0.5
                                color: "#00ffff"
                            }
                            GradientStop {
                                position: 4 / 6
                                color: "#0000ff"
                            }
                            GradientStop {
                                position: 5 / 6
                                color: "#ff00ff"
                            }
                            GradientStop {
                                position: 1
                                color: "#ff0000"
                            }
                        }
                    }
                    handle: Rectangle {
                        x: hueBar.visualPosition * (hueBar.width - width)
                        y: 2
                        implicitWidth: 12
                        implicitHeight: 20
                        radius: 4
                        color: "white"
                        border.color: "#333333"
                    }
                }
                RowLayout {
                    Rectangle {
                        implicitWidth: 32
                        implicitHeight: 32
                        radius: Math.min(5, appTheme.radius)
                        color: editor.draft
                        border.color: editor.ui.edge
                    }
                    Label {
                        text: "HEX"
                    }
                    Field {
                        id: hexField
                        objectName: "hexField"
                        Accessible.name: "HEX"
                        validator: RegularExpressionValidator {
                            regularExpression: /^#?[a-fA-F0-9]{6}$/
                        }
                        onTextEdited: if (acceptableInput)
                            editor.setColor(text.startsWith("#") ? text : "#" + text, hexField)
                    }
                    AppButton {
                        hint: qsTr("Copy HEX")
                        symbol: "copy"
                        enabled: editor.valid
                        onClicked: editor.ui.copy(editor.hex)
                    }
                    AppButton {
                        objectName: "favoriteColor"
                        symbol: "star"
                        selected: editor.ui.prefs.favorites.includes(editor.hex)
                        enabled: editor.valid
                        hint: selected ? qsTr("Remove from favorites") : qsTr("Add to favorites")
                        onClicked: editor.ui.favorite(editor.hex)
                    }
                }
                RowLayout {
                    Label {
                        text: "R"
                    }
                    Channel {
                        id: red
                        Accessible.name: qsTr("Red")
                    }
                    Label {
                        text: "G"
                    }
                    Channel {
                        id: green
                        Accessible.name: qsTr("Green")
                    }
                    Label {
                        text: "B"
                    }
                    Channel {
                        id: blue
                        Accessible.name: qsTr("Blue")
                    }
                }
                RowLayout {
                    AppButton {
                        text: qsTr("Before")
                        onClicked: editor.setColor(editor.ui.backend.color)
                    }
                    Rectangle { implicitWidth: 24; implicitHeight: 24; radius: 5; color: editor.ui.backend.color }
                    Slider {
                        id: temperature
                        Layout.fillWidth: true
                        Accessible.name: qsTr("White temperature")
                        from: 2000; to: 9000; stepSize: 100; value: 6500
                        onMoved: editor.setColor(editor.white(value))
                    }
                    AppButton { text: Math.round(temperature.value) + " K"; onClicked: editor.setColor(editor.white(temperature.value)) }
                }
                Label {
                    Layout.fillWidth: true
                    wrapMode: Text.Wrap
                    color: editor.ui.muted
                    text: editor.ui.message || (!editor.valid ? editor.hex === "#000000" ? qsTr("Use the power switch to turn the light off.") : qsTr("Choose a valid color or brightness.") : qsTr("Only Apply changes the keyboard color."))
                }
                Label {
                    text: qsTr("Favorites")
                    font.weight: Font.Medium
                }
                Swatches {
                    id: favorites
                    reorder: true
                    onMoved: (from, to) => {
                        const list = colors.slice();
                        list.splice(to, 0, list.splice(from, 1)[0]);
                        editor.ui.updatePrefs({favorites: list});
                    }
                    visible: colors.length > 0
                    colors: editor.ui.prefs.favorites
                    selected: editor.hex
                    onPicked: hex => editor.setColor(hex)
                }
                Label {
                    visible: !favorites.colors.length
                    Layout.fillWidth: true
                    color: editor.ui.muted
                    text: qsTr("Use the star to save a color.")
                }
                Label {
                    text: qsTr("Recent")
                    visible: recent.visible
                    font.weight: Font.Medium
                }
                Swatches {
                    id: recent
                    visible: colors.length > 0
                    colors: editor.ui.prefs.recent
                    selected: editor.hex
                    onPicked: hex => editor.setColor(hex)
                }
            }
        }
        RowLayout {
            Layout.alignment: Qt.AlignRight
            AppButton {
                text: qsTr("Cancel")
                onClicked: editor.close()
            }
            AppButton {
                objectName: "applyColor"
                text: qsTr("Apply")
                primary: true
                enabled: editor.valid && editor.ui.canEdit
                onClicked: {
                    editor.ui.backend.chooseColor(editor.hex);
                    editor.close();
                }
            }
        }
    }
    Connections {
        target: appLocale
        function onPicked(hex) { if (editor.opened) editor.setColor(hex); }
        function onPickerFailed() { editor.ui.notify(qsTr("Could not start the color picker.")); }
    }
}
