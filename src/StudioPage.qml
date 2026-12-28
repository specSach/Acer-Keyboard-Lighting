pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var studio: ui.studio
    readonly property string hex: ui.studioColor
    readonly property bool loaded: !!hex
    spacing: 12
    Rectangle {
        Layout.fillWidth: true
        implicitHeight: page.loaded ? 144 : 184
        radius: appTheme.radius
        color: page.ui.panel
        border.color: page.ui.edge
        DropArea {
            anchors.fill: parent
            enabled: !page.studio.loading
            onDropped: drop => {
                if (drop.hasUrls && drop.urls.length === 1) page.studio.dropFile(drop.urls[0]);
            }
        }
        Image {
            anchors.fill: parent
            anchors.margins: 8
            source: page.studio.source
            asynchronous: false
            cache: false
            fillMode: Image.PreserveAspectFit
        }
        ColumnLayout {
            visible: !page.loaded
            anchors.centerIn: parent
            width: parent.width - 32
            spacing: 10
            Glyph {
                Layout.alignment: Qt.AlignHCenter
                name: "palette"
                ink: page.ui.accent
                implicitWidth: 38
                implicitHeight: 38
            }
            Label {
                Layout.fillWidth: true
                font.bold: true
                horizontalAlignment: Text.AlignHCenter
                wrapMode: Text.Wrap
                text: page.studio.loading ? qsTr("Analyzing…")
                      : page.studio.error ? qsTr("Could not extract colors")
                      : qsTr("Find colors in an image")
            }
            Label {
                Layout.fillWidth: true
                horizontalAlignment: Text.AlignHCenter
                color: page.ui.muted
                wrapMode: Text.Wrap
                text: page.studio.error === "size" ? qsTr("Choose an image up to 32 MiB, 24 MP and 16384 pixels per side.")
                      : page.studio.error === "empty" ? qsTr("The image is too dark or transparent. Try another one.")
                      : page.studio.error ? qsTr("Choose a readable PNG, JPEG or WebP file.")
                      : qsTr("Preview up to six shades without changing your wallpaper.")
            }
        }
    }
    RowLayout {
        spacing: 8
        AppButton {
            text: qsTr("Open image")
            symbol: "image"
            primary: !page.loaded
            enabled: !page.studio.loading
            onClicked: page.ui.chooseFile("studio", qsTr("Open image"))
        }
        Label {
            Layout.fillWidth: true
            text: page.studio.file || "PNG · JPEG · WebP"
            textFormat: Text.PlainText
            color: page.ui.muted
            elide: Text.ElideMiddle
        }
        AppButton {
            objectName: "clearStudio"
            visible: page.loaded
            symbol: "close"
            hint: qsTr("Clear preview")
            onClicked: page.studio.clear()
        }
    }
    RowLayout {
        visible: page.loaded
        spacing: 6
        Repeater {
            model: page.studio.colors
            AbstractButton {
                id: swatch
                required property string modelData
                required property int index
                objectName: "studioSwatch" + index
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                Layout.preferredHeight: 44
                Accessible.name: modelData.toUpperCase()
                Accessible.checkable: true
                Accessible.checked: page.hex === modelData
                hoverEnabled: true
                ToolTip.visible: hovered
                ToolTip.text: Accessible.name
                ToolTip.delay: 400
                onClicked: page.ui.studioColor = modelData
                Keys.onReturnPressed: click()
                background: Rectangle {
                    color: swatch.modelData
                    radius: Math.min(7, appTheme.radius)
                    border.width: swatch.visualFocus || swatch.hovered ? 2 : 1
                    border.color: swatch.visualFocus || swatch.hovered ? appTheme.foreground : page.ui.edge
                    Glyph {
                        anchors.centerIn: parent
                        name: "check"
                        visible: swatch.modelData === page.hex
                        ink: parent.color.r * 0.299 + parent.color.g * 0.587 + parent.color.b * 0.114 > 0.55 ? "#11131a" : "white"
                    }
                }
            }
        }
    }
    KeyboardView {
        Layout.preferredHeight: Math.min(187, Math.round(width * 0.30) + 22)
        visible: page.loaded && page.ui.prefs.keyboard
        tint: page.hex || "transparent"
        brightness: page.ui.backend.brightness
        animate: page.ui.prefs.animations && page.ui.active && visible
    }
    RowLayout {
        visible: page.loaded
        spacing: 8
        Label {
            Layout.fillWidth: true
            font.family: "Adwaita Mono"
            font.weight: Font.DemiBold
            text: page.hex.toUpperCase()
        }
        AppButton {
            symbol: "copy"
            hint: qsTr("Copy HEX")
            onClicked: page.ui.copy(page.hex)
        }
        AppButton {
            objectName: "studioFavorite"
            symbol: "star"
            selected: page.ui.prefs.favorites.includes(page.hex)
            hint: selected ? qsTr("Remove from favorites") : qsTr("Add to favorites")
            onClicked: page.ui.favorite(page.hex)
        }
        AppButton {
            objectName: "studioApply"
            text: qsTr("Apply")
            primary: true
            enabled: page.ui.canEdit && page.loaded && page.hex !== page.ui.backend.color
            onClicked: page.ui.backend.chooseColor(page.hex)
        }
    }
    Label {
        Layout.fillWidth: true
        visible: page.loaded && (page.ui.selectedMode !== "manual" || !page.ui.backend.enabled)
        wrapMode: Text.Wrap
        color: page.ui.muted
        text: page.ui.selectedMode !== "manual" ? qsTr("Press 1 to switch to Manual before applying a color.")
              : qsTr("Your settings will apply when you turn the light on.")
    }
}
