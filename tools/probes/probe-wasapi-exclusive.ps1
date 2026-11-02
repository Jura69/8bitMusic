# Probe a render endpoint: which PCM formats WASAPI accepts in EXCLUSIVE mode,
# device periods, and whether the endpoint exposes hardware volume.
param([string]$DeviceId = '{0.0.0.00000000}.{ffd12cd5-6c5d-4efb-934d-3d5030359e99}')

Add-Type -Language CSharp -TypeDefinition @'
using System;
using System.Runtime.InteropServices;

[ComImport, Guid("BCDE0395-E52F-467C-8E3D-C4579291692E")] class MMDeviceEnumeratorCo {}

[ComImport, Guid("A95664D2-9614-4F35-A746-DE8DB63617E6"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDeviceEnumerator {
  int EnumAudioEndpoints(int dataFlow, int mask, out IntPtr devices);
  int GetDefaultAudioEndpoint(int dataFlow, int role, out IMMDevice dev);
  int GetDevice([MarshalAs(UnmanagedType.LPWStr)] string id, out IMMDevice dev);
}
[ComImport, Guid("D666063F-1587-4E43-81F1-B948E807363F"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IMMDevice {
  int Activate(ref Guid iid, int clsCtx, IntPtr p, [MarshalAs(UnmanagedType.IUnknown)] out object o);
}
[ComImport, Guid("1CB9AD4C-DBFA-4c32-B178-C2F568A703B2"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioClient {
  [PreserveSig] int Initialize(int share, int flags, long dur, long period, IntPtr fmt, IntPtr session);
  [PreserveSig] int GetBufferSize(out uint n);
  [PreserveSig] int GetStreamLatency(out long l);
  [PreserveSig] int GetCurrentPadding(out uint p);
  [PreserveSig] int IsFormatSupported(int share, IntPtr fmt, out IntPtr closest);
  [PreserveSig] int GetMixFormat(out IntPtr fmt);
  [PreserveSig] int GetDevicePeriod(out long def, out long min);
}
[ComImport, Guid("5CDF2C82-841E-4546-9722-0CF74078229A"), InterfaceType(ComInterfaceType.InterfaceIsIUnknown)]
interface IAudioEndpointVolume {
  int RegisterControlChangeNotify(IntPtr a); int UnregisterControlChangeNotify(IntPtr a);
  int GetChannelCount(out uint c); int SetMasterVolumeLevel(float l, IntPtr g);
  int SetMasterVolumeLevelScalar(float l, IntPtr g); int GetMasterVolumeLevel(out float l);
  int GetMasterVolumeLevelScalar(out float l); int SetChannelVolumeLevel(uint c, float l, IntPtr g);
  int SetChannelVolumeLevelScalar(uint c, float l, IntPtr g); int GetChannelVolumeLevel(uint c, out float l);
  int GetChannelVolumeLevelScalar(uint c, out float l); int SetMute(bool m, IntPtr g); int GetMute(out bool m);
  int GetVolumeStepInfo(out uint s, out uint n); int VolumeStepUp(IntPtr g); int VolumeStepDown(IntPtr g);
  int QueryHardwareSupport(out uint mask);
  int GetVolumeRange(out float mn, out float mx, out float inc);
}

public static class Probe {
  static IMMDevice Dev(string id) {
    var e = (IMMDeviceEnumerator)new MMDeviceEnumeratorCo();
    IMMDevice d; Marshal.ThrowExceptionForHR(e.GetDevice(id, out d)); return d;
  }
  static IAudioClient Client(IMMDevice d) {
    Guid iid = typeof(IAudioClient).GUID; object o;
    Marshal.ThrowExceptionForHR(d.Activate(ref iid, 23, IntPtr.Zero, out o)); return (IAudioClient)o;
  }
  // Build WAVEFORMATEXTENSIBLE (40 bytes) for integer PCM or IEEE float.
  static IntPtr Wfx(int rate, int container, int valid, bool isFloat) {
    IntPtr p = Marshal.AllocCoTaskMem(40);
    short ch = 2; short align = (short)(ch * container / 8);
    Marshal.WriteInt16(p, 0, unchecked((short)0xFFFE)); Marshal.WriteInt16(p, 2, ch);
    Marshal.WriteInt32(p, 4, rate); Marshal.WriteInt32(p, 8, rate * align);
    Marshal.WriteInt16(p, 12, align); Marshal.WriteInt16(p, 14, (short)container);
    Marshal.WriteInt16(p, 16, 22); Marshal.WriteInt16(p, 18, (short)valid); Marshal.WriteInt32(p, 20, 3);
    byte[] g = new Guid(isFloat ? "00000003-0000-0010-8000-00aa00389b71" : "00000001-0000-0010-8000-00aa00389b71").ToByteArray();
    Marshal.Copy(g, 0, p + 24, 16); return p;
  }
  public static string Run(string id) {
    var sb = new System.Text.StringBuilder();
    var d = Dev(id); var c = Client(d);
    long def, min; c.GetDevicePeriod(out def, out min);
    sb.AppendLine(string.Format("DevicePeriod default={0}us min={1}us", def / 10, min / 10));
    int[] rates = { 44100, 48000, 88200, 96000, 176400, 192000, 352800, 384000, 705600, 768000 };
    int[][] fmts = { new[]{16,16,0}, new[]{24,24,0}, new[]{32,24,0}, new[]{32,32,0}, new[]{32,32,1} };
    foreach (var f in fmts) {
      sb.Append(string.Format("{0,-22}", (f[2]==1 ? "float32" : "int " + f[1] + "-in-" + f[0])));
      foreach (var r in rates) {
        IntPtr w = Wfx(r, f[0], f[1], f[2] == 1); IntPtr cl;
        int hr = c.IsFormatSupported(1, w, out cl); Marshal.FreeCoTaskMem(w);
        sb.Append(string.Format(" {0}:{1}", r / 100 / 10.0, hr == 0 ? "OK" : "--"));
      }
      sb.AppendLine();
    }
    Guid vid = typeof(IAudioEndpointVolume).GUID; object vo;
    d.Activate(ref vid, 23, IntPtr.Zero, out vo); var v = (IAudioEndpointVolume)vo;
    uint mask; v.QueryHardwareSupport(out mask);
    float mn, mx, inc; v.GetVolumeRange(out mn, out mx, out inc);
    sb.AppendLine(string.Format("HardwareSupport mask=0x{0:X} (1=volume,2=mute,4=meter) range {1}..{2} dB step {3}", mask, mn, mx, inc));
    return sb.ToString();
  }
}
'@
[Probe]::Run($DeviceId)
