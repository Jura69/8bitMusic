# Probe an ASIO driver (read-mostly): channels, PCM rates, native DSD support and DSD rates.
# The only state change is switching IO format to DSD and back to PCM.
param([string]$Clsid = '{76A83A33-C1E5-4105-959F-793B5B5D16D1}')

Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;
using System.Text;
using System.Threading;

public static class AsioProbe {
  [DllImport("ole32.dll")] static extern int CoInitialize(IntPtr r);
  [DllImport("ole32.dll")] static extern int CoCreateInstance(ref Guid clsid, IntPtr outer, int ctx, ref Guid iid, out IntPtr ppv);

  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int FnPtr(IntPtr self, IntPtr a);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int FnVoid(IntPtr self);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int Fn2(IntPtr self, out int a, out int b);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int Fn4(IntPtr self, out int a, out int b, out int c, out int d);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int FnDbl(IntPtr self, double r);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int FnDblOut(IntPtr self, out double r);
  [UnmanagedFunctionPointer(CallingConvention.ThisCall)] delegate int FnFuture(IntPtr self, int sel, IntPtr opt);

  static T F<T>(IntPtr self, int idx) {
    IntPtr vt = Marshal.ReadIntPtr(self);
    return Marshal.GetDelegateForFunctionPointer<T>(Marshal.ReadIntPtr(vt, idx * IntPtr.Size));
  }
  const int kAsioSetIoFormat = 0x23111961, kAsioGetIoFormat = 0x23111983, kAsioCanDoIoFormat = 0x23112004;

  static string ChannelType(IntPtr a) {
    IntPtr ci = Marshal.AllocHGlobal(64); for (int i = 0; i < 64; i++) Marshal.WriteByte(ci, i, 0);
    Marshal.WriteInt32(ci, 0, 0); Marshal.WriteInt32(ci, 4, 0); // channel 0, output
    F<FnPtr>(a, 18)(a, ci);
    int type = Marshal.ReadInt32(ci, 16); string name = Marshal.PtrToStringAnsi(ci + 20);
    Marshal.FreeHGlobal(ci); return "out0 '" + name + "' sampleType=" + type;
  }
  static string Rates(IntPtr a, double[] rates) {
    var sb = new StringBuilder();
    foreach (var r in rates) sb.Append(" " + (r / 1000) + "k:" + (F<FnDbl>(a, 12)(a, r) == 0 ? "OK" : "--"));
    return sb.ToString();
  }

  public static string Run(string clsidStr) {
    string result = ""; var t = new Thread(() => {
      var sb = new StringBuilder();
      try {
        CoInitialize(IntPtr.Zero);
        Guid clsid = new Guid(clsidStr); IntPtr a;
        int hr = CoCreateInstance(ref clsid, IntPtr.Zero, 1, ref clsid, out a);
        if (hr != 0) { sb.AppendLine("CoCreateInstance failed 0x" + hr.ToString("X")); result = sb.ToString(); return; }
        int ok = F<FnPtr>(a, 3)(a, IntPtr.Zero);
        IntPtr nm = Marshal.AllocHGlobal(64); F<FnPtr>(a, 4)(a, nm);
        sb.AppendLine("init=" + ok + " name=" + Marshal.PtrToStringAnsi(nm) + " version=" + F<FnVoid>(a, 5)(a));
        Marshal.FreeHGlobal(nm);
        int ins, outs; F<Fn2>(a, 9)(a, out ins, out outs); sb.AppendLine("channels in=" + ins + " out=" + outs);
        int mn, mx, pref, gran; F<Fn4>(a, 11)(a, out mn, out mx, out pref, out gran);
        sb.AppendLine("buffer min=" + mn + " max=" + mx + " pref=" + pref + " gran=" + gran);
        double cur; F<FnDblOut>(a, 13)(a, out cur); sb.AppendLine("current rate=" + cur);
        sb.AppendLine("PCM rates:" + Rates(a, new double[]{44100,48000,88200,96000,176400,192000,352800,384000,705600,768000}));
        sb.AppendLine("PCM " + ChannelType(a));

        IntPtr fmt = Marshal.AllocHGlobal(512); for (int i = 0; i < 512; i++) Marshal.WriteByte(fmt, i, 0);
        Marshal.WriteInt32(fmt, 0, 1); // kASIODSDFormat
        int can = F<FnFuture>(a, 22)(a, kAsioCanDoIoFormat, fmt);
        sb.AppendLine("canDo DSD: 0x" + can.ToString("X") + (can == 0x3f4847a0 ? " (ASE_SUCCESS)" : ""));
        IntPtr g = Marshal.AllocHGlobal(512); for (int i = 0; i < 512; i++) Marshal.WriteByte(g, i, 0xFF);
        int gr = F<FnFuture>(a, 22)(a, kAsioGetIoFormat, g);
        sb.AppendLine("get IoFormat: 0x" + gr.ToString("X") + " current=" + Marshal.ReadInt32(g, 0)); Marshal.FreeHGlobal(g);
        if (can != 0x3f4847a0) {
          int s2 = F<FnFuture>(a, 22)(a, kAsioSetIoFormat, fmt);
          sb.AppendLine("set DSD directly: 0x" + s2.ToString("X"));
          if (s2 == 0x3f4847a0) can = s2;
        }
        if (can == 0x3f4847a0) {
          int set = F<FnFuture>(a, 22)(a, kAsioSetIoFormat, fmt);
          sb.AppendLine("set DSD: 0x" + set.ToString("X"));
          sb.AppendLine("DSD rates (DSD64..DSD512):" + Rates(a, new double[]{2822400,5644800,11289600,22579200,45158400}));
          sb.AppendLine("DSD " + ChannelType(a));
          Marshal.WriteInt32(fmt, 0, 0); // back to kASIOPCMFormat
          sb.AppendLine("restore PCM: 0x" + F<FnFuture>(a, 22)(a, kAsioSetIoFormat, fmt).ToString("X"));
        }
        Marshal.FreeHGlobal(fmt);
        F<FnVoid>(a, 2)(a); // Release
      } catch (Exception e) { sb.AppendLine("ERROR " + e); }
      result = sb.ToString();
    });
    t.SetApartmentState(ApartmentState.STA); t.Start(); t.Join(); return result;
  }
}
'@
[AsioProbe]::Run($Clsid)
