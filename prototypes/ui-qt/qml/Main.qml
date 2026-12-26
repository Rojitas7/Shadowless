import QtQuick
import QtQuick.Window
import Shadowless

Window {
    id: root
    width: 1100; height: 700; visible: true; title: "Shadowless (Qt Quick prototype)"
    color: "#0f1115"
    property string page: "library"        // library | player | settings
    property string filter: ""
    property var current: null
    property bool toastOn: false
    readonly property color accent: "#7c5cff"
    readonly property var games: ["", "Valorant", "Apex", "Counter-Strike 2", "Overwatch", "Minecraft", "Fortnite"]
    property var shown: filter === "" ? clips : clips.filter(c => c.game === filter)

    function openClip(c) { current = c; page = "player"; player.loadFile(fixtureDir + "/clips/clip-0" + (1 + Math.floor(Math.random() * 3)) + ".mp4") }
    function showToast() { toastOn = true; toastTimer.restart() }
    Timer { id: toastTimer; interval: 2500; onTriggered: root.toastOn = false }
    Shortcut { sequence: "N"; onActivated: root.showToast() }
    Shortcut { sequence: "Escape"; onActivated: { if (root.page === "player") player.command(["stop"]); root.page = "library" } }

    // open/close stress (SHADOWLESS_CYCLES=N): open clip 0.75 s -> leave 0.75 s, N times, then quit
    property int cyc: 0
    Timer { running: cycles > 0; interval: 750; repeat: true
        onTriggered: { if (root.cyc >= cycles * 2) { console.warn("CYCLES_DONE " + cycles); Qt.quit() }
            else if (root.cyc % 2 === 0) root.openClip({name: "clip-04"}); else { player.command(["stop"]); root.page = "library" }
            root.cyc++ } }
    // scripted scenario for --bench: library -> player -> toast -> settings
    Timer { running: benchSeconds > 0; interval: 2000; onTriggered: root.openClip(clips[3]) }
    Timer { running: benchSeconds > 0; interval: 5000; onTriggered: root.showToast() }
    Timer { running: benchSeconds > 0; interval: 7000; onTriggered: { player.command(["stop"]); root.page = "settings" } }

    Row {
        anchors.fill: parent
        Rectangle {   // sidebar
            width: 200; height: parent.height; color: "#14171d"
            Column {
                anchors { top: parent.top; left: parent.left; right: parent.right; margins: 16 } spacing: 8
                Text { text: "Shadowless"; color: "white"; font.pixelSize: 20; font.bold: true; bottomPadding: 12 }
                Repeater {
                    model: [["library", "Clips"], ["settings", "Audio"]]
                    delegate: Rectangle {
                        width: parent.width; height: 36; radius: 8
                        color: root.page === modelData[0] ? Qt.rgba(0.49, 0.36, 1, 0.25) : (ma.containsMouse ? "#1c2028" : "transparent")
                        Behavior on color { ColorAnimation { duration: 120 } }
                        Text { anchors.verticalCenter: parent.verticalCenter; x: 12; text: modelData[1]; color: "white" }
                        MouseArea { id: ma; anchors.fill: parent; hoverEnabled: true; onClicked: { if (root.page === "player") player.command(["stop"]); root.page = modelData[0] } }
                    }
                }
            }
        }
        Item {
            width: parent.width - 200; height: parent.height; clip: true
            // ---------- library ----------
            Item {
                anchors.fill: parent; opacity: root.page === "library" ? 1 : 0; visible: opacity > 0
                x: root.page === "library" ? 0 : -24
                Behavior on opacity { NumberAnimation { duration: 160 } }
                Behavior on x { NumberAnimation { duration: 160; easing.type: Easing.OutCubic } }
                Row {
                    id: chips; x: 20; y: 16; spacing: 8
                    Repeater {
                        model: root.games
                        delegate: Rectangle {
                            height: 28; width: t.width + 24; radius: 14
                            color: root.filter === modelData ? root.accent : "#1c2028"
                            Behavior on color { ColorAnimation { duration: 120 } }
                            Text { id: t; anchors.centerIn: parent; text: modelData === "" ? "All" : modelData; color: "white"; font.pixelSize: 12 }
                            MouseArea { anchors.fill: parent; onClicked: root.filter = modelData }
                        }
                    }
                }
                GridView {
                    id: grid; anchors { top: chips.bottom; left: parent.left; right: parent.right; bottom: parent.bottom; margins: 20 }
                    cellWidth: 232; cellHeight: 172; model: root.shown; cacheBuffer: 400
                    delegate: Item {
                        width: grid.cellWidth; height: grid.cellHeight
                        Rectangle {
                            id: card; anchors.centerIn: parent; width: 216; height: 156; radius: 10; color: "#1a1e26"; clip: true
                            scale: m.containsMouse ? 1.03 : 1
                            Behavior on scale { NumberAnimation { duration: 120; easing.type: Easing.OutCubic } }
                            Image { source: modelData.thumb; width: parent.width; height: 122; sourceSize: Qt.size(320, 180); asynchronous: true; fillMode: Image.PreserveAspectCrop }
                            Text { x: 10; y: 128; text: modelData.game + "  ·  " + modelData.len; color: "#c8cdd6"; font.pixelSize: 12 }
                            MouseArea { id: m; anchors.fill: parent; hoverEnabled: true; onClicked: root.openClip(modelData) }
                        }
                    }
                }
            }
            // ---------- player ----------
            Item {
                anchors.fill: parent; opacity: root.page === "player" ? 1 : 0   // stays "visible": an invisible FBO item never creates its renderer
                MpvItem { id: player; objectName: "player"; anchors { left: parent.left; right: parent.right; top: parent.top; bottom: bar.top } }
                Behavior on opacity { NumberAnimation { duration: 160 } }
                Column {
                    id: bar; anchors { left: parent.left; right: parent.right; bottom: parent.bottom } height: 96; spacing: 8; padding: 12
                    Row { spacing: 12
                        Rectangle { width: 64; height: 28; radius: 14; color: root.accent
                            Text { anchors.centerIn: parent; text: player.pause ? "Play" : "Pause"; color: "white" }
                            MouseArea { anchors.fill: parent; onClicked: player.pause = !player.pause } }
                        Text { color: "#c8cdd6"; anchors.verticalCenter: parent.verticalCenter
                            text: (root.current ? root.current.name : "") + "   " + player.position.toFixed(1) + " / " + player.duration.toFixed(1) + " s" }
                    }
                    Item {   // timeline with trim handles
                        id: tl; width: bar.width - 24; height: 36
                        property real inP: 0.15; property real outP: 0.85
                        Rectangle { anchors.fill: parent; radius: 6; color: "#1c2028" }
                        Row { anchors.fill: parent; anchors.margins: 4; spacing: 2   // fake waveform bars
                            Repeater { model: 120; delegate: Rectangle { width: (tl.width - 8 - 238) / 120; height: 6 + 22 * Math.abs(Math.sin(index * 0.37) * Math.cos(index * 0.11)); anchors.verticalCenter: parent.verticalCenter; color: "#3a4150" } } }
                        Rectangle { x: tl.inP * tl.width; width: (tl.outP - tl.inP) * tl.width; height: parent.height; color: Qt.rgba(0.49, 0.36, 1, 0.22); border.color: root.accent; radius: 4 }
                        Rectangle { x: player.duration > 0 ? player.position / player.duration * tl.width : 0; width: 2; height: parent.height; color: "white" }
                        Repeater { model: 2; delegate: Rectangle { width: 10; height: tl.height; radius: 3; color: root.accent
                            x: (index === 0 ? tl.inP : tl.outP) * tl.width - 5
                            MouseArea { anchors.fill: parent; drag.target: parent; drag.axis: Drag.XAxis; drag.minimumX: -5; drag.maximumX: tl.width - 5
                                onPositionChanged: { var p = (parent.x + 5) / tl.width; if (index === 0) tl.inP = Math.min(p, tl.outP - 0.02); else tl.outP = Math.max(p, tl.inP + 0.02) } } } }
                        MouseArea { anchors.fill: parent; z: -1; onClicked: (e) => player.position = e.x / tl.width * player.duration }
                    }
                }
            }
            // ---------- audio settings ----------
            Item {
                anchors.fill: parent; opacity: root.page === "settings" ? 1 : 0; visible: opacity > 0
                Behavior on opacity { NumberAnimation { duration: 160 } }
                Column { x: 28; y: 28; spacing: 18; width: 520
                    Text { text: "Audio"; color: "white"; font.pixelSize: 22; font.bold: true }
                    Repeater { model: ["PC", "Game", "Microphone"]
                        delegate: Row { spacing: 16
                            Text { width: 110; text: modelData; color: "#c8cdd6"; anchors.verticalCenter: parent.verticalCenter }
                            Rectangle { id: track; width: 260; height: 6; radius: 3; color: "#262b35"; anchors.verticalCenter: parent.verticalCenter; property real v: 0.7
                                Rectangle { width: parent.v * parent.width; height: parent.height; radius: 3; color: root.accent }
                                Rectangle { x: parent.v * parent.width - 8; y: -5; width: 16; height: 16; radius: 8; color: "white" }
                                MouseArea { anchors.fill: parent; anchors.margins: -8; onPositionChanged: (e) => parent.v = Math.max(0, Math.min(1, (e.x - parent.mapFromItem(this, 0, 0).x) / parent.width)); onPressed: (e) => parent.v = Math.max(0, Math.min(1, (e.x + 8) / parent.width)) } }
                            Rectangle { width: 44; height: 24; radius: 12; color: sw.on ? root.accent : "#262b35"; anchors.verticalCenter: parent.verticalCenter; property bool on: true; id: sw
                                Behavior on color { ColorAnimation { duration: 120 } }
                                Rectangle { y: 3; x: sw.on ? 23 : 3; width: 18; height: 18; radius: 9; color: "white"; Behavior on x { NumberAnimation { duration: 120 } } }
                                MouseArea { anchors.fill: parent; onClicked: sw.on = !sw.on } }
                        }
                    }
                }
            }
        }
    }
    // ---------- saved-clip toast ----------
    Rectangle {
        id: toast; width: 280; height: 56; radius: 12; color: "#1e232d"; border.color: root.accent
        x: root.width - width - 20; y: root.toastOn ? 20 : -height - 8
        Behavior on y { NumberAnimation { duration: 220; easing.type: Easing.OutCubic } }
        Text { anchors.centerIn: parent; text: "Clip saved  ·  Valorant  ·  30 s"; color: "white" }
    }
    // ---------- transparent click-through overlay (separate window) ----------
    Window {
        visible: !noOverlay; width: 180; height: 48; x: 24; y: 24; color: "transparent"
        flags: Qt.FramelessWindowHint | Qt.WindowStaysOnTopHint | Qt.WindowTransparentForInput | Qt.Tool
        Rectangle { anchors.fill: parent; radius: 24; color: "#99000000"
            Row { anchors.centerIn: parent; spacing: 10
                Rectangle { width: 12; height: 12; radius: 6; color: "#ff4d4d"; anchors.verticalCenter: parent.verticalCenter
                    SequentialAnimation on opacity { loops: Animation.Infinite; NumberAnimation { to: 0.3; duration: 700 } NumberAnimation { to: 1; duration: 700 } } }
                Text { text: "Replay · 120 s"; color: "white" } } }
    }
}
