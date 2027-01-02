// SPDX-License-Identifier: GPL-3.0-only
using System;
using System.Drawing;
using System.Runtime.InteropServices;

// Native UI Automation exposes FullDescription, which the .NET Framework
// AutomationElement API predates. Keep these COM slots in SDK order.
[ComImport, Guid("30cbe57d-d9d0-452a-ab13-7ac5ac4825ee"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAutomation
{
    void CompareElements();
    void CompareRuntimeIds();
    void GetRootElement();
    IElement ElementFromHandle(IntPtr hwnd);
    void ElementFromPoint();
    void GetFocusedElement();
    void GetRootElementBuildCache();
    void ElementFromHandleBuildCache();
    void ElementFromPointBuildCache();
    void GetFocusedElementBuildCache();
    void CreateTreeWalker();
    void ControlViewWalker();
    void ContentViewWalker();
    void RawViewWalker();
    void RawViewCondition();
    void ControlViewCondition();
    void ContentViewCondition();
    void CreateCacheRequest();
    void CreateTrueCondition();
    void CreateFalseCondition();
    [return: MarshalAs(UnmanagedType.Interface)]
    object CreatePropertyCondition(int property, [MarshalAs(UnmanagedType.Struct)] object value);
}

[ComImport, Guid("d22108aa-8ac5-49a5-837b-37bbb3d7591e"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IElement
{
    void SetFocus();
    void GetRuntimeId();
    void FindFirst();
    IElements FindAll(int scope, [MarshalAs(UnmanagedType.Interface)] object condition);
    void FindFirstBuildCache();
    void FindAllBuildCache();
    void BuildUpdatedCache();
    [return: MarshalAs(UnmanagedType.Struct)]
    object GetCurrentPropertyValue(int property);
    void GetCurrentPropertyValueEx();
    void GetCachedPropertyValue();
    void GetCachedPropertyValueEx();
    void GetCurrentPatternAs();
    void GetCachedPatternAs();
    [return: MarshalAs(UnmanagedType.IUnknown)]
    object GetCurrentPattern(int pattern);
}

[ComImport, Guid("14314595-b4bc-4055-95f2-58f2e42c9855"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IElements
{
    int Length();
    IElement GetElement(int index);
}

[ComImport, Guid("fb377fbe-8ea6-46d5-9c73-6499642d3059"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IInvoke
{
    void Invoke();
}

public sealed class Desktop
{
    const int Bounds = 30001, ControlType = 30003, Name = 30005, Enabled = 30010;
    const int AutomationId = 30011, Offscreen = 30022, FullDescription = 30159;
    const int Descendants = 4, InvokePattern = 10000;
    readonly IAutomation automation = (IAutomation)Activator.CreateInstance(
        Type.GetTypeFromCLSID(new Guid("ff48dba4-60ef-4201-aa87-54103eef594e")));
    readonly int processId;
    public Desktop(int processId) { this.processId = processId; }

    delegate bool Visitor(IntPtr window, IntPtr data);
    [DllImport("user32.dll")] static extern bool EnumWindows(Visitor visitor, IntPtr data);
    [DllImport("user32.dll")] static extern int GetWindowThreadProcessId(IntPtr window, out int pid);
    [DllImport("user32.dll")] static extern bool IsWindowVisible(IntPtr window);
    [DllImport("user32.dll")] static extern bool PostMessage(IntPtr window, int message, IntPtr w, IntPtr l);
    [DllImport("user32.dll")] static extern IntPtr GetForegroundWindow();
    [DllImport("user32.dll")] static extern IntPtr WindowFromPoint(Point point);
    [DllImport("user32.dll")] static extern bool SetCursorPos(int x, int y);
    [DllImport("user32.dll")] static extern bool GetCursorPos(out Point point);
    [DllImport("user32.dll")] static extern void mouse_event(int flags, int x, int y, int data, IntPtr extra);
    [DllImport("user32.dll")] static extern IntPtr SetThreadDpiAwarenessContext(IntPtr context);
    [DllImport("user32.dll")] static extern IntPtr GetDC(IntPtr window);
    [DllImport("user32.dll")] static extern int ReleaseDC(IntPtr window, IntPtr dc);
    [DllImport("gdi32.dll")] static extern uint GetPixel(IntPtr dc, int x, int y);

    [DllImport("user32.dll")] static extern bool GetClientRect(IntPtr window, [Out] int[] rect);
    [DllImport("user32.dll")] static extern bool ClientToScreen(IntPtr window, ref Point point);
    [DllImport("user32.dll")] static extern bool GetWindowRect(IntPtr window, [Out] int[] rect);
    [DllImport("user32.dll")] static extern uint GetDpiForWindow(IntPtr window);
    [DllImport("user32.dll")] static extern bool IsZoomed(IntPtr window);

    public sealed class Control
    {
        internal readonly IntPtr window;
        internal readonly IElement element;
        internal Control(IntPtr window, IElement element)
        {
            this.window = window;
            this.element = element;
        }
        public bool Matches(int type, string label, string description)
        {
            return (int)element.GetCurrentPropertyValue(ControlType) == type
                && !(bool)element.GetCurrentPropertyValue(Offscreen)
                && (String.IsNullOrEmpty(label) || (string)element.GetCurrentPropertyValue(Name) == label)
                && (String.IsNullOrEmpty(description) || (string)element.GetCurrentPropertyValue(FullDescription) == description);
        }
        public void Invoke()
        {
            if (!(bool)element.GetCurrentPropertyValue(Enabled)) throw new InvalidOperationException();
            var action = element.GetCurrentPattern(InvokePattern) as IInvoke;
            if (action == null) throw new NotSupportedException();
            action.Invoke();
        }
        public bool HasKeyboardFocus {
            get {
                if (GetForegroundWindow() != window) throw new InvalidOperationException();
                return (bool)element.GetCurrentPropertyValue(30008);
            }
        }
        public bool IsEnabled { get { return (bool)element.GetCurrentPropertyValue(Enabled); } }

        // Physical distances to the four client edges, followed by width and height.
        public int[] LayoutBounds()
        {
            var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            try
            {
                var origin = new Point();
                var client = new int[4];
                if (previous == IntPtr.Zero || GetDpiForWindow(window) != 96 || IsZoomed(window)
                    || !ClientToScreen(window, ref origin) || !GetClientRect(window, client)
                    || client[2] < 800 || client[3] < 540 || GetForegroundWindow() != window
                    || (bool)element.GetCurrentPropertyValue(Offscreen))
                    throw new InvalidOperationException();
                var box = (double[])element.GetCurrentPropertyValue(Bounds);
                int x = (int)box[0] - origin.X, y = (int)box[1] - origin.Y;
                int w = (int)box[2], h = (int)box[3];
                if (w <= 0 || h <= 0 || x < 0 || y < 0 || x + w > client[2] || y + h > client[3])
                    throw new InvalidOperationException();
                return new [] { x, y, client[2] - x - w, client[3] - y - h, w, h };
            }
            finally { SetThreadDpiAwarenessContext(previous); }
        }

        // The library pane must meet the same five-pixel margin as the toolbar.
        // Return the index of its first border pixel, including on a wider window.
        public int PaneMargin(bool bottom)
        {
            var box = LayoutBounds();
            int width = box[0] + box[2] + box[4];
            int height = box[1] + box[3] + box[5];
            var point = new Point(width / 2, bottom ? height - 1 : 0);
            var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            var dc = GetDC(IntPtr.Zero);
            try
            {
                if (previous == IntPtr.Zero || dc == IntPtr.Zero || !ClientToScreen(window, ref point))
                    throw new InvalidOperationException();
                uint background = GetPixel(dc, point.X, point.Y);
                for (int i = 0; i <= 12; ++i)
                {
                    uint pixel = GetPixel(dc, point.X, point.Y);
                    if (pixel == uint.MaxValue || WindowFromPoint(point) != window)
                        throw new InvalidOperationException();
                    if (pixel != background) return i;
                    point.Y += bottom ? -1 : 1;
                }
                return -1;
            }
            finally
            {
                if (dc != IntPtr.Zero) ReleaseDC(IntPtr.Zero, dc);
                SetThreadDpiAwarenessContext(previous);
            }
        }

        // Sample a line perpendicular to the divider away from the nested intersection.
        // The visible gap and the transparent resize target are independent.
        public int DividerGap(bool column)
        {
            var box = LayoutBounds();
            var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            var dc = GetDC(IntPtr.Zero);
            try
            {
                var point = new Point(box[0] + box[4] * (column ? 2 : 3) / 4,
                                      box[1] + box[5] / 2);
                if (previous == IntPtr.Zero || dc == IntPtr.Zero || !ClientToScreen(window, ref point))
                    throw new InvalidOperationException();
                if (!SetCursorPos(point.X + 32, point.Y + 32)) throw new InvalidOperationException();
                System.Threading.Thread.Sleep(200);
                int width = 1;
                uint center = GetPixel(dc, point.X, point.Y);
                foreach (int direction in new [] { -1, 1 })
                    for (int i = 1; i <= 10; ++i)
                    {
                        var sample = new Point(point.X + (column ? direction * i : 0),
                                               point.Y + (column ? 0 : direction * i));
                        if (WindowFromPoint(sample) != window) throw new InvalidOperationException();
                        uint pixel = GetPixel(dc, sample.X, sample.Y);
                        if (pixel == uint.MaxValue || center == uint.MaxValue)
                            throw new InvalidOperationException();
                        if (pixel != center) break;
                        width++;
                    }
                return width;
            }
            finally
            {
                if (dc != IntPtr.Zero) ReleaseDC(IntPtr.Zero, dc);
                SetThreadDpiAwarenessContext(previous);
            }
        }
        public void CheckFrame(Control minimize, Control zoom)
        {
            var previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            try
            {
                var origin = new Point();
                var client = new int[4];
                var outer = new int[4];
                double scale = GetDpiForWindow(window) / 96.0;
                if (previous == IntPtr.Zero || scale <= 0 || !GetWindowRect(window, outer)
                    || !GetClientRect(window, client) || !ClientToScreen(window, ref origin)
                    || IsZoomed(window) || Math.Abs(origin.Y - outer[1]) > 2 * scale)
                    throw new InvalidOperationException();
                var close = (double[])element.GetCurrentPropertyValue(Bounds);
                double gap = (origin.X + client[2] - close[0] - close[2]) / scale;
                if (gap < 3 || gap > 20 || close[1] < origin.Y || close[1] - origin.Y > 18 * scale)
                    throw new InvalidOperationException();
                int offset = 0;
                foreach (var button in new [] { this, zoom, minimize })
                {
                    if (button == null) break;
                    var box = (double[])button.element.GetCurrentPropertyValue(Bounds);
                    if (button.window != window || Math.Abs(box[2] - 44 * scale) > 2
                        || Math.Abs(box[3] - 32 * scale) > 2 || Math.Abs(box[1] - close[1]) > 1
                        || Math.Abs(close[0] - box[0] - offset * scale) > 2)
                        throw new InvalidOperationException();
                    offset += 44;
                }
            }
            finally { SetThreadDpiAwarenessContext(previous); }
        }
        public void CloseWindow()
        {
            if (!PostMessage(window, 0x0010, IntPtr.Zero, IntPtr.Zero)) throw new InvalidOperationException();
        }
        static void VerifyTile(Point center, int width, int height)
        {
            // Sample only the interior of the synthetic tile. Keep colors local.
            IntPtr dc = GetDC(IntPtr.Zero);
            if (dc == IntPtr.Zero) throw new InvalidOperationException();
            try
            {
                uint first = GetPixel(dc, center.X, center.Y);
                if (first == uint.MaxValue) throw new InvalidOperationException();
                for (int y = -height / 3; y <= height / 3; y += 4)
                    for (int x = -width / 3; x <= width / 3; x += 4)
                    {
                        var point = new Point(center.X + x, center.Y + y);
                        uint color = GetPixel(dc, point.X, point.Y);
                        if (color == uint.MaxValue) throw new InvalidOperationException();
                        if (color != first) return;
                    }
                throw new InvalidOperationException();
            }
            finally { ReleaseDC(IntPtr.Zero, dc); }
        }
        public void Click(bool verifyPixels)
        {
            if (!(bool)element.GetCurrentPropertyValue(Enabled)) throw new InvalidOperationException();
            IntPtr previous = SetThreadDpiAwarenessContext(new IntPtr(-4));
            if (previous == IntPtr.Zero) throw new InvalidOperationException();
            try
            {
                var rect = (double[])element.GetCurrentPropertyValue(Bounds);
                int width = (int)rect[2], height = (int)rect[3];
                if (width < 16 || height < 16 || width > 1024 || height > 1024)
                    throw new InvalidOperationException();
                var center = new Point((int)rect[0] + width / 2, (int)rect[1] + height / 2);
                if (GetForegroundWindow() != window || WindowFromPoint(center) != window)
                    throw new InvalidOperationException();
                if (verifyPixels) VerifyTile(center, width, height);
                Point cursor;
                if (!SetCursorPos(center.X, center.Y) || !GetCursorPos(out cursor) || cursor != center
                    || GetForegroundWindow() != window || WindowFromPoint(cursor) != window)
                    throw new InvalidOperationException();
                mouse_event(2, 0, 0, 0, IntPtr.Zero);
                mouse_event(4, 0, 0, 0, IntPtr.Zero);
            }
            finally { SetThreadDpiAwarenessContext(previous); }
        }
    }

    public Control Find(string id)
    {
        var condition = automation.CreatePropertyCondition(AutomationId, id);
        Control result = null;
        bool duplicate = false;
        Exception failure = null;
        EnumWindows(delegate(IntPtr hwnd, IntPtr unused) {
            int pid;
            GetWindowThreadProcessId(hwnd, out pid);
            if (pid != processId || !IsWindowVisible(hwnd)) return true;
            try
            {
                var matches = automation.ElementFromHandle(hwnd).FindAll(Descendants, condition);
                int count = matches.Length();
                if (count > 1 || (count == 1 && result != null)) duplicate = true;
                if (count == 1) result = new Control(hwnd, matches.GetElement(0));
                return !duplicate;
            }
            catch (COMException error) { failure = error; return false; }
        }, IntPtr.Zero);
        if (failure != null) throw failure;
        if (duplicate) throw new InvalidOperationException();
        return result;
    }
}
