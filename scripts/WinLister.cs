using System;
using System.Runtime.InteropServices;
using System.Text;

public static class WinLister
{
    public delegate bool EnumProc(IntPtr h, IntPtr l);

    [DllImport("user32.dll")]
    public static extern bool EnumWindows(EnumProc cb, IntPtr l);

    [DllImport("user32.dll", CharSet = CharSet.Unicode)]
    public static extern int GetWindowTextW(IntPtr h, StringBuilder s, int n);

    [DllImport("user32.dll")]
    public static extern bool IsWindowVisible(IntPtr h);

    [DllImport("user32.dll")]
    public static extern uint GetWindowThreadProcessId(IntPtr h, out uint pid);

    [DllImport("user32.dll")]
    public static extern bool SetForegroundWindow(IntPtr h);

    [DllImport("user32.dll")]
    public static extern bool BringWindowToTop(IntPtr h);

    [DllImport("user32.dll")]
    public static extern IntPtr GetForegroundWindow();

    [DllImport("kernel32.dll")]
    public static extern uint GetCurrentThreadId();

    [DllImport("user32.dll")]
    public static extern bool AttachThreadInput(uint a, uint b, bool f);

    public static string List()
    {
        var sb = new StringBuilder();
        EnumWindows((h, l) =>
        {
            if (!IsWindowVisible(h)) return true;
            var s = new StringBuilder(300);
            GetWindowTextW(h, s, 300);
            if (s.Length > 0)
            {
                uint pid;
                GetWindowThreadProcessId(h, out pid);
                sb.AppendLine(h.ToInt64() + "|" + pid + "|" + s.ToString());
            }
            return true;
        }, IntPtr.Zero);
        return sb.ToString();
    }

    public static IntPtr Find(string title)
    {
        IntPtr found = IntPtr.Zero;
        EnumWindows((h, l) =>
        {
            if (!IsWindowVisible(h)) return true;
            var s = new StringBuilder(300);
            GetWindowTextW(h, s, 300);
            if (s.ToString() == title) { found = h; return false; }
            return true;
        }, IntPtr.Zero);
        return found;
    }

    public static void Raise(IntPtr h)
    {
        uint pid;
        uint fgTid = GetWindowThreadProcessId(GetForegroundWindow(), out pid);
        uint myTid = GetCurrentThreadId();
        AttachThreadInput(myTid, fgTid, true);
        BringWindowToTop(h);
        SetForegroundWindow(h);
        AttachThreadInput(myTid, fgTid, false);
    }
}
