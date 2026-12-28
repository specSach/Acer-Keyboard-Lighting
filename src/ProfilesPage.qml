pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var lib: ui.cfg.library
    readonly property var names: Object.keys(lib.profiles)
    readonly property string name: input.text.trim()
    readonly property bool exists: names.includes(name)
    property string selected
    property string deleting
    spacing: 11
    enabled: ui.ready
    component Note: Label {
        Layout.fillWidth: true
        wrapMode: Text.Wrap
        color: page.ui.muted
        textFormat: Text.PlainText
    }
    Label { text: qsTr("Saved profiles"); font.bold: true }
    Note { text: qsTr("Save the current mode, manual color, brightness, wallpaper algorithm, transitions, effects and power settings.") }
    RowLayout {
        TextField {
            id: input
            objectName: "profileName"
            Layout.fillWidth: true
            Layout.minimumWidth: 80
            maximumLength: 32
            placeholderText: qsTr("Profile name")
            selectByMouse: true
        }
        AppButton {
            objectName: "saveProfile"
            primary: true
            enabled: !!page.name && !page.exists && page.names.length < 32
            text: qsTr("Save current")
            onClicked: {
                page.ui.revise("save", {name: page.name});
                input.clear();
            }
        }
    }
    Repeater {
        model: page.names
        ColumnLayout {
            id: row
            required property string modelData
            readonly property var preset: page.lib.profiles[modelData]
            readonly property bool selected: page.selected === modelData
            Layout.fillWidth: true
            RowLayout {
                Rectangle {
                    implicitWidth: 26
                    implicitHeight: 26
                    radius: 13
                    visible: row.preset.mode === "manual"
                    color: row.preset.manual
                }
                ColumnLayout {
                    spacing: 1
                    Label {
                        Layout.fillWidth: true
                        elide: Text.ElideRight
                        textFormat: Text.PlainText
                        text: row.modelData
                        font.weight: Font.Medium
                    }
                    Note {
                        text: (row.preset.mode === "manual" ? qsTr("Manual") : row.preset.mode === "theme" ? qsTr("Theme") :
                            page.ui.names[page.ui.algorithms.indexOf(row.preset.algorithm)]) + " · " + row.preset.brightness + "%"
                    }
                }
                AppButton {
                    text: qsTr("Apply")
                    onClicked: page.ui.revise("use", {name: row.modelData})
                }
                AppButton {
                    symbol: "edit"
                    hint: qsTr("Manage profile")
                    selected: row.selected
                    onClicked: {
                        page.selected = row.selected ? "" : row.modelData;
                        page.deleting = "";
                    }
                }
            }
            ColumnLayout {
                visible: row.selected
                TextField {
                    id: destination
                    Layout.fillWidth: true
                    maximumLength: 32
                    placeholderText: qsTr("New name")
                    readonly property bool valid: !!text.trim() && !page.names.includes(text.trim())
                }
                GridLayout {
                    columns: page.width < 450 ? 2 : 3
                    AppButton {
                        text: qsTr("Export")
                        onClicked: page.ui.chooseFile("export-profile:" + row.modelData, qsTr("Export profile"))
                    }
                    AppButton {
                        text: qsTr("Rename")
                        enabled: destination.valid
                        onClicked: page.ui.revise("rename", {name: row.modelData, to: destination.text.trim()})
                    }
                    AppButton {
                        text: qsTr("Duplicate")
                        enabled: destination.valid && page.names.length < 32
                        onClicked: page.ui.revise("duplicate", {name: row.modelData, to: destination.text.trim()})
                    }
                    AppButton {
                        text: page.deleting === row.modelData ? qsTr("Confirm deletion") : qsTr("Delete")
                        onClicked: {
                            if (page.deleting === row.modelData) {
                                page.ui.revise("delete", {name: row.modelData});
                                page.selected = "";
                            } else page.deleting = row.modelData;
                        }
                    }
                }
            }
        }
    }
    AppButton {
        text: qsTr("Import profile")
        symbol: "upload"
        enabled: page.names.length < 32
        onClicked: page.ui.chooseFile("import-profile", qsTr("Import profile"))
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Label { text: qsTr("Omarchy themes"); font.bold: true }
    SettingSwitch {
        text: qsTr("Separate settings for %1").arg(page.ui.cfg.theme || "—")
        value: !!page.lib.bound
        enabled: !!page.ui.cfg.theme
        onRequested: state => page.ui.revise(state === "on" ? "bind" : "unbind", {theme: page.ui.cfg.theme})
    }
    Note { text: qsTr("While linked, changes to mode, color, algorithm and brightness belong to this theme. Unlink to return to the general settings.") }
    Repeater {
        model: Object.keys(page.lib.themes).filter(key => key !== page.lib.bound)
        RowLayout {
            required property string modelData
            Note { text: parent.modelData }
            AppButton {
                text: qsTr("Unlink")
                onClicked: page.ui.revise("unbind", {theme: parent.modelData})
            }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Note { text: qsTr("Export and import all profiles and links in Settings → Backup.") }
    AppButton { text: qsTr("Settings"); symbol: "settings"; onClicked: page.ui.section = 4 }
}
