pragma ComponentBehavior: Bound
import QtQuick
import QtQuick.Controls
import QtQuick.Layouts

ColumnLayout {
    id: page
    required property var ui
    readonly property var prefs: ui.prefs
    readonly property var report: JSON.parse(ui.backend.diagnostics)
    readonly property var analysis: JSON.parse(ui.backend.samples)
    property bool calibrate: false
    function calibrateChannels(rgb) {
        ui.revise("correction", {value: Object.assign({}, ui.cfg.correction, {rgb})});
    }
    spacing: 13
    enabled: !ui.backend.busy
    Label { text: qsTr("Language"); font.bold: true }
    RowLayout {
        Repeater {
            model: [qsTr("System"), "English", "Русский"]
            AppButton {
                required property int index
                required property string modelData
                readonly property string code: ["system", "en", "ru"][index]
                objectName: "language-" + code
                Layout.fillWidth: true
                Layout.preferredWidth: 1
                selected: page.prefs.language === code
                text: modelData
                onClicked: page.ui.updatePrefs({language: code})
            }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    SettingSwitch {
        text: qsTr("Interface animations")
        value: page.prefs.animations
        onRequested: state => page.ui.updatePrefs({animations: state === "on"})
    }
    SettingSwitch {
        text: qsTr("Show keyboard preview")
        value: page.prefs.keyboard
        onRequested: state => page.ui.updatePrefs({keyboard: state === "on"})
    }
    SettingSwitch {
        text: qsTr("Remember window size")
        value: page.prefs.remember
        onRequested: state => page.ui.updatePrefs({remember: state === "on"})
    }
    SettingSwitch {
        text: qsTr("Restore lighting at login")
        value: page.prefs.restore
        onRequested: state => page.ui.updatePrefs({restore: state === "on"})
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    Label { text: qsTr("Backup"); font.bold: true }
    Label {
        text: qsTr("Save lighting, profiles, automation, preferences and colors in one JSON file.")
        color: page.ui.muted
        Layout.fillWidth: true
        wrapMode: Text.Wrap
    }
    RowLayout {
        AppButton {
            text: qsTr("Export")
            enabled: !page.ui.backend.saving
            symbol: "download"
            onClicked: page.ui.chooseFile("export", qsTr("Export settings"))
        }
        AppButton {
            text: qsTr("Import")
            symbol: "upload"
            enabled: page.ui.ready && !page.ui.backend.saving
            onClicked: page.ui.chooseFile("import", qsTr("Import settings"))
        }
    }
    AppButton {
        text: qsTr("Restore last backup")
        enabled: !page.ui.backend.saving && (page.ui.ready || page.ui.backend.statusCode === "invalid-profile")
        onClicked: page.ui.ask(page.ui.backend.available ? "previous" : "recover")
    }
    AppButton {
        objectName: "resetAll"
        text: qsTr("Reset all settings")
        enabled: page.ui.ready && !page.ui.backend.saving
        onClicked: page.ui.ask("reset")
    }
    RowLayout {
        Label { text: qsTr("Appearance"); Layout.fillWidth: true }
        ComboBox {
            readonly property var styles: ["omarchy","system","light","dark"]
            model: ["Omarchy", qsTr("System"), qsTr("Light"), qsTr("Dark")]
            currentIndex: styles.indexOf(page.prefs.appearance)
            onActivated: i => page.ui.updatePrefs({appearance: styles[i]})
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    AppButton {
        text: qsTr("RGB calibration")
        symbol: "settings"
        selected: page.calibrate
        onClicked: page.calibrate = !page.calibrate
    }
    ColumnLayout {
        visible: page.calibrate
        enabled: page.ui.ready
        Repeater {
            model: [qsTr("Red"), qsTr("Green"), qsTr("Blue")]
            Adjuster {
                required property string modelData
                required property int index
                title: modelData
                amount: page.ui.cfg.correction.rgb[index]
                onEdited: v => {
                    const rgb = page.ui.cfg.correction.rgb.slice();
                    rgb[index] = v;
                    page.calibrateChannels(rgb);
                }
            }
        }
        Adjuster {
            title: qsTr("Brightness gamma")
            minimum: 100; maximum: 300; suffix: "×0.01"
            amount: page.ui.cfg.correction.gamma
            onEdited: v => page.ui.revise("correction", {value: Object.assign({}, page.ui.cfg.correction, {gamma: v})})
        }
        Adjuster {
            title: qsTr("Gamma floor")
            enabled: page.ui.cfg.correction.gamma > 100
            amount: page.ui.cfg.correction.floor
            onEdited: v => page.ui.revise("correction", {value: Object.assign({}, page.ui.cfg.correction, {floor: v})})
        }
        GridLayout {
            columns: page.width < 430 ? 1 : 2
            AppButton {
                text: qsTr("Test white")
                enabled: page.ui.cfg.effective_brightness > 0
                onClicked: page.ui.backend.configure("test-white")
            }
            AppButton {
                text: qsTr("Restore defaults")
                onClicked: page.ui.revise("correction", {value: Object.assign({}, page.ui.cfg.correction, {rgb: [100,100,100], gamma: 100, floor: 1})})
            }
        }
    }
    Label { text: qsTr("Diagnostics"); font.bold: true }
    AppButton {
        text: qsTr("Measure service load") + " · 3 " + qsTr("s")
        enabled: page.ui.backend.performance !== "running"
        onClicked: page.ui.backend.measure()
    }
    Label {
        Layout.fillWidth: true; wrapMode: Text.Wrap
        visible: !!page.ui.backend.performance
        text: {
            const result = page.ui.backend.performance;
            if (!result || result === "running") return qsTr("Checking…");
            if (result === "unavailable") return qsTr("Service inactive or counters unavailable.");
            const data = JSON.parse(result);
            return "CPU: " + data.cpu_percent.toFixed(3) + "%  ·  cgroup: " + (data.memory_bytes / 1048576).toFixed(2) + " MiB";
        }
    }
    AppButton {
        text: qsTr("Check connection")
        symbol: "refresh"
        onClicked: page.ui.backend.diagnose(false)
    }
    AppButton {
        text: qsTr("Restore lighting")
        enabled: page.ui.ready && page.ui.cfg.enabled
        onClicked: page.ui.backend.configure("restore")
    }
    ColumnLayout {
        visible: page.report.cache !== undefined
        function stateText(value) { return value ? qsTr("On") : qsTr("Off"); }
        Label {
            id: reportText
            Layout.fillWidth: true
            wrapMode: Text.Wrap
            textFormat: Text.PlainText
            text: [
                (page.report.model || "—") + " · " + (page.report.board || "—") + " · BIOS " + (page.report.bios || "—"),
                "Keyboard Lighting · v" + Qt.application.version,
                "intel_backlight: " + parent.stateText(page.report.panel),
                qsTr("Controller: %1").arg(page.report.error || (page.report.controller ? "OK" : "—")),
                "ACPI: " + parent.stateText(page.report.driver),
                "Omarchy: " + parent.stateText(page.report.sync),
                qsTr("Event monitor: %1").arg(parent.stateText(page.report.monitor)),
                qsTr("Target brightness: %1%").arg(page.ui.cfg.effective_brightness || 0),
                qsTr("Idle stage: %1").arg(page.ui.cfg.state?.idle || 0),
                qsTr("Display or lock limit: %1").arg(parent.stateText(page.ui.cfg.state?.locked)),
                qsTr("Sleep: %1").arg(parent.stateText(page.ui.cfg.state?.sleeping)),
                qsTr("Palettes: %1 / 128").arg(page.report.cache || 0),
                qsTr("Source: %1").arg(page.ui.cfg.source || "—") + " · " + page.ui.cfg.algorithm,
                qsTr("Last command: %1 ms").arg(page.ui.backend.elapsed),
                qsTr("Last preview: %1").arg(page.analysis.ms === undefined ? "—" :
                    page.analysis.ms + " " + qsTr("ms") + (page.analysis.cached ? qsTr(" (cached palette)") : ""))
            ].join("\n")
        }
        Label { visible: page.report.cleared === false; text: qsTr("Could not clear the cache.") }
        GridLayout {
            columns: page.width < 430 ? 1 : 2
            AppButton { text: qsTr("Copy report"); symbol: "copy"; onClicked: appLocale.copy(reportText.text) }
            AppButton { text: qsTr("Clear cache"); onClicked: page.ui.backend.diagnose(true) }
        }
    }
    Rectangle { Layout.fillWidth: true; implicitHeight: 1; color: page.ui.edge }
    RowLayout {
        Image { source: "qrc:/acer-kbd.svg"; sourceSize.width: 128; sourceSize.height: 128; Layout.preferredWidth: 56; Layout.preferredHeight: 56 }
        ColumnLayout {
            Label { text: "Keyboard Lighting  ·  v" + Qt.application.version; font.bold: true }
            Label { text: "A715-59G · RTH · BIOS V1.16 · MIT"; color: page.ui.muted; font.pixelSize: 13 }
        }
    }
    readonly property string repo: "https://github.com/specSach/Acer-Keyboard-Lighting"
    property string latest
    property string changes
    property bool checking: false
    AppButton {
        text: page.checking ? qsTr("Checking…") : qsTr("Check for updates")
        enabled: !page.checking
        onClicked: {
            const request = new XMLHttpRequest();
            page.checking = true;
            request.onreadystatechange = function() {
                if (request.readyState !== XMLHttpRequest.DONE) return;
                page.checking = false;
                try {
                    const release = JSON.parse(request.responseText);
                    if (request.status !== 200 || !/^v\d+\.\d+\.\d+$/.test(release.tag_name)) throw Error();
                    page.latest = release.tag_name;
                    page.changes = String(release.body || "").slice(0, 900);
                } catch (e) { page.ui.notify(qsTr("Could not reach GitHub.")); }
            };
            request.open("GET", "https://api.github.com/repos/specSach/Acer-Keyboard-Lighting/releases/latest");
            request.send();
        }
    }
    Label {
        visible: !!page.latest
        textFormat: Text.PlainText
        Layout.fillWidth: true; wrapMode: Text.Wrap
        text: qsTr("Latest stable: %1").arg(page.latest) + "\n" + page.changes
    }
    AppButton { text: qsTr("Releases on GitHub"); onClicked: Qt.openUrlExternally(page.repo + "/releases") }
}
