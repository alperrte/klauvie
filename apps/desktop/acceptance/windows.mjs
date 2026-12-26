// Real mouse clicks and window titles. Windows lets a program bring another one to the front only
// after the user really clicked in it, so a click made through the page would not be the same.
import { execFileSync } from 'node:child_process';

const SOURCE = `
using System; using System.Runtime.InteropServices; using System.Text; using System.Threading;
public static class Screen {
  delegate bool Each(IntPtr window, IntPtr data);
  [StructLayout(LayoutKind.Sequential)] struct Point { public int X, Y; }
  [StructLayout(LayoutKind.Sequential)] struct Rect { public int Left, Top, Right, Bottom; }
  [DllImport("user32.dll")] static extern bool EnumWindows(Each each, IntPtr data);
  [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
  [DllImport("user32.dll", CharSet = CharSet.Unicode)] static extern int GetWindowText(IntPtr window, StringBuilder text, int size);
  [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, out Rect rect);
  [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);
  [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
  [DllImport("user32.dll")] static extern IntPtr GetAncestor(IntPtr window, uint which);
  [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
  [DllImport("user32.dll")] static extern bool SetForegroundWindow(IntPtr window);
  [DllImport("user32.dll")] static extern bool ShowWindow(IntPtr window, int how);
  [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
  [DllImport("user32.dll")] static extern void mouse_event(uint what, int x, int y, uint data, UIntPtr extra);
  [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, uint message, IntPtr w, IntPtr l);
  static string Title(IntPtr window) {
    var text = new StringBuilder(300);
    GetWindowText(window, text, text.Capacity);
    return text.ToString();
  }
  // The largest one, because Klauvie's notification window has the same title.
  static IntPtr Find(string title) {
    var found = IntPtr.Zero; long largest = 0;
    EnumWindows((window, data) => {
      Rect r;
      if (IsWindowVisible(window) && Title(window).Contains(title) && GetWindowRect(window, out r)) {
        long size = (long)(r.Right - r.Left) * (r.Bottom - r.Top);
        if (size > largest) { largest = size; found = window; }
      }
      return true;
    }, IntPtr.Zero);
    if (found == IntPtr.Zero) throw new Exception("no window: " + title);
    return found;
  }
  public static string Front() { return Title(GetForegroundWindow()); }
  public static void Close(string title) { PostMessage(Find(title), 0x10, IntPtr.Zero, IntPtr.Zero); }
  public static void Maximize(string title) { ShowWindow(Find(title), 3); }
  public static IntPtr Raise(string title) {
    var window = Find(title);
    // Windows lets only the program with the last input change the window in front.
    mouse_event(1, 0, 0, 0, UIntPtr.Zero);
    SetForegroundWindow(window);
    Thread.Sleep(400);
    if (GetForegroundWindow() != window) throw new Exception("not in front: " + title);
    return window;
  }
  public static void Click(string title, int x, int y) {
    var window = Raise(title);
    var point = new Point { X = x, Y = y };
    ClientToScreen(window, ref point);
    var hit = GetAncestor(WindowFromPoint(point), 2);
    if (hit != window) throw new Exception("covered by: " + Title(hit));
    SetCursorPos(point.X, point.Y);
    Thread.Sleep(100);
    mouse_event(2, 0, 0, 0, UIntPtr.Zero);
    mouse_event(4, 0, 0, 0, UIntPtr.Zero);
  }
}`;

function screen(call) {
  const script = `$ProgressPreference = 'SilentlyContinue'; $ErrorActionPreference = 'Stop'
[Console]::OutputEncoding = [Text.Encoding]::UTF8
Add-Type -TypeDefinition @'
${SOURCE}
'@
[Screen]::${call}`;
  const file = 'powershell.exe';
  const encoded = Buffer.from(script, 'utf16le').toString('base64');
  try {
    return execFileSync(file, ['-NoProfile', '-NonInteractive', '-EncodedCommand', encoded], {
      encoding: 'utf8',
      stdio: 'pipe',
    }).trim();
  } catch (error) {
    const reason = /(no window|covered by|not in front): [^"_]*/.exec(error.stderr)?.[0];
    throw new Error(reason ?? `${call} failed`, { cause: error.stderr });
  }
}

/** The title of the window that has the keyboard. */
export const frontTitle = () => screen('Front()');

/** Asks the window to close, like its own X. */
export const closeWindow = (title) => screen(`Close('${title}')`);

export const maximizeWindow = (title) => screen(`Maximize('${title}')`);

/** Gives the window the keyboard. */
export const raiseWindow = (title) => screen(`Raise('${title}') | Out-Null`);

/** Clicks with the real mouse on something in a page that fills the window. */
export async function realClick(title, target) {
  await target.scrollIntoViewIfNeeded();
  const box = await target.boundingBox();
  const scale = await target.evaluate(() => devicePixelRatio);
  const x = Math.round((box.x + box.width / 2) * scale);
  const y = Math.round((box.y + box.height / 2) * scale);
  screen(`Click('${title}', ${x}, ${y})`);
}
