"""Compile and exercise the production title parser without Android dependencies."""
import os
from pathlib import Path
import shutil
import subprocess
import tempfile
import unittest


ROOT = Path(__file__).resolve().parents[1]
SOURCE = ROOT / "stellarium-rust/android/app/src/main/java/dev/vzxen/stellarium/DaemonStatusReceiver.java"


class ProfileTitleTest(unittest.TestCase):
    def test_production_parser(self):
        java_home = os.environ.get("JAVA_HOME")
        javac = str(Path(java_home) / "bin/javac.exe") if java_home else shutil.which("javac")
        java = str(Path(java_home) / "bin/java.exe") if java_home else shutil.which("java")
        self.assertTrue(javac and java, "Set JAVA_HOME to a JDK to run this regression test")
        source = SOURCE.read_text(encoding="utf-8")
        start = source.index("    private static int profileFor(String title) {")
        opening = source.index("{", start)
        depth = 1
        end = opening + 1
        while depth:
            depth += (source[end] == "{") - (source[end] == "}")
            end += 1
        method = source[start:end]
        bridge = (SOURCE.parent / "RootBridge.java").read_text(encoding="utf-8")
        start = bridge.index("    private static String gameSessionText(String raw, String pids) {")
        end = bridge.index("\n    private static int profileNumber", start)
        method += "\n" + bridge[start:end]
        harness = r"""import java.util.Locale;
public final class ProfileTitleHarness {
METHOD
    public static void main(String[] args) {
        String[] titles = {
            "Performance Profile", "Balanced Profile", "ECO Mode",
            "Performance Guard", "  ECO MODE  ", "performance profile",
            "FPS Recorder", "FPS Recorder started", "FPS Recorder stopped",
            "Recorder", "Recovery", "Performance summary",
            "Balanced Profile backup", "ECO Mode disabled", ""
        };
        int[] expected = {1, 2, 3, 2, 3, 1, -1, -1, -1, -1, -1, -1, -1, -1, -1};
        int currentProfile = 1;
        for (int i = 0; i < titles.length; i++) {
            int actual = profileFor(titles[i]);
            if (actual != expected[i]) {
                throw new AssertionError(titles[i] + ": " + actual);
            }
        }
        for (String title : new String[]{"FPS Recorder", "FPS Recorder stopped"}) {
            int profile = profileFor(title);
            if (profile > 0) currentProfile = profile;
        }
        if (currentProfile != 1) throw new AssertionError("Recorder changed Performance");
        String[][] sessions = {
            {"", "", "Game status unavailable"},
            {"NULL 0 0\\nTime: 18:00:00", "", "No game session detected"},
            {"com.mobile.legends 123 10001", "123", "com.mobile.legends · Main process running · daemon session detected"},
            {"com.mobile.legends 123 10001", "123 456", "com.mobile.legends · Main process running · daemon session detected"},
            {"com.mobile.legends 123 10001", "stopped", "com.mobile.legends · Main process stopped · daemon session still present"},
            {"com.mobile.legends 123 10001", "unknown", "com.mobile.legends · Process status unknown · daemon session detected"},
            {"com.mobile.legends 123 10001", "", "com.mobile.legends · Process status unknown · daemon session detected"},
            {"bad;command", "123", "Game status unavailable"}
        };
        for (String[] session : sessions) {
            String actual = gameSessionText(session[0], session[1]);
            if (!actual.equals(session[2])) throw new AssertionError(actual);
        }
        System.out.println("15 title cases, recorder sequence and 8 game-session cases passed");
    }
}
""".replace("METHOD", method)
        with tempfile.TemporaryDirectory(prefix="stellarium-title-test-") as directory:
            path = Path(directory) / "ProfileTitleHarness.java"
            path.write_text(harness, encoding="utf-8")
            subprocess.run([javac, "-d", directory, str(path)], check=True, timeout=60)
            subprocess.run([java, "-cp", directory, "ProfileTitleHarness"], check=True, timeout=30)


if __name__ == "__main__":
    unittest.main()
