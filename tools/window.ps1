Add-Type -AssemblyName System.Drawing
Add-Type -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
public static class PreviewTest {
 [DllImport("user32.dll")] public static extern bool SetWindowPos(IntPtr hwnd,IntPtr after,int x,int y,int w,int h,uint flags);
 [DllImport("user32.dll")] public static extern uint GetDpiForWindow(IntPtr hwnd);
 [StructLayout(LayoutKind.Sequential)] public struct Box {public int x,y,w,h;}
 [DllImport("user32.dll")] public static extern bool GetClientRect(IntPtr h,out Box r);
 [DllImport("user32.dll")] public static extern IntPtr FindWindowEx(IntPtr parent,IntPtr after,string cls,string text);
 [DllImport("user32.dll")] public static extern uint GetWindowThreadProcessId(IntPtr h,out int pid);
 [DllImport("user32.dll")] public static extern bool PostMessage(IntPtr h,int id,IntPtr w,IntPtr l);
 [DllImport("user32.dll")] public static extern bool PrintWindow(IntPtr hwnd,IntPtr dc,uint flags);
 [DllImport("user32.dll",CharSet=CharSet.Unicode)] public static extern IntPtr SendMessage(IntPtr h,int id,IntPtr w,string text);
 [DllImport("user32.dll")] public static extern IntPtr SetThreadDpiAwarenessContext(IntPtr dpiContext);
 public static IntPtr Find(int target){ return FindClass(target,"Skimflare.Preview"); }
 public static IntPtr FindClass(int target,string cls){
  IntPtr h=IntPtr.Zero;
  while ((h=FindWindowEx(IntPtr.Zero,h,cls,null))!=IntPtr.Zero){int pid;GetWindowThreadProcessId(h,out pid);if(pid==target)return h;}
  return IntPtr.Zero;
 }
}
'@
