// Adds the input mode badges to assets\*.cur and writes assets\ime\*.cur.
// Build.ps1 compiles and runs this with the C# compiler included in Windows.
//   ime-cursors.exe <folder>                       draw the cursors
//   ime-cursors.exe <folder> --preview <file.png>  verify them and draw a sheet
using System;
using System.IO;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;

static class ImeCursors
{
    static readonly int[] Sizes = {32, 40, 48, 56, 64, 72, 80, 96, 112, 128};
    static readonly string[] Shapes = {"text", "arrow", "hand", "no"};
    static readonly string[] Modes = {"alpha", "hiragana", "katakana"};
    static readonly string[] Letters = {"A", "\u3042", "\u30ab"};
    static readonly Color[] Accent = {
        Color.FromArgb(215, 215, 215), Color.FromArgb(240, 118, 171), Color.FromArgb(61, 221, 216)
    };
    const int Gap = 2;
    const int Overlap = 4;
    const int Header = 40;

    sealed class ImageFrame {
        public int Size, HotX, HotY;
        // Top-down, unpremultiplied ARGB. Source pixels stay at exactly (x,y).
        public int[] Pixels;
        public ImageFrame(int size, int hotX, int hotY) {
            Size = size; HotX = hotX; HotY = hotY;
            Pixels = new int[size * size];
        }
        public Rectangle Bounds() {
            int left=Size, top=Size, right=0, bottom=0;
            for (int i=0; i<Pixels.Length; i++) {
                if ((Pixels[i] >> 24) == 0) continue;
                int x=i%Size, y=i/Size;
                left=Math.Min(left,x); top=Math.Min(top,y);
                right=Math.Max(right,x+1); bottom=Math.Max(bottom,y+1);
            }
            if (right<=left || bottom<=top) throw new InvalidDataException("Empty cursor");
            return Rectangle.FromLTRB(left,top,right,bottom);
        }
        public Bitmap Bitmap() {
            var b = new Bitmap(Size, Size, PixelFormat.Format32bppArgb);
            var data = b.LockBits(new Rectangle(0,0,Size,Size),ImageLockMode.WriteOnly,b.PixelFormat);
            try { Marshal.Copy(Pixels,0,data.Scan0,Pixels.Length); }
            finally { b.UnlockBits(data); }
            return b;
        }
    }

    static int MaskStride(int n) { return (n+31)/32*4; }
    static int FrameLength(int n) { return Header + n * (4*n + MaskStride(n)); }

    static ImageFrame ReadFrame(byte[] bytes, int index, int scale) {
        int entry=6+index*16, n=Sizes[index]*scale;
        int offset=BitConverter.ToInt32(bytes,entry+12);
        int x=BitConverter.ToUInt16(bytes,entry+4), y=BitConverter.ToUInt16(bytes,entry+6);
        if (BitConverter.ToInt32(bytes,0)!=0x20000 || BitConverter.ToUInt16(bytes,4)!=Sizes.Length
            || bytes[entry]!=n%256 || bytes[entry+1]!=n%256 || x>=n || y>=n
            || BitConverter.ToInt32(bytes,entry+8)!=FrameLength(n)
            || BitConverter.ToInt32(bytes,offset)!=Header || BitConverter.ToInt32(bytes,offset+4)!=n
            || BitConverter.ToInt32(bytes,offset+8)!=2*n || BitConverter.ToInt32(bytes,offset+12)!=0x200001
            || BitConverter.ToInt32(bytes,offset+16)!=0) {
            throw new InvalidDataException("Unexpected source CUR frame");
        }
        var src = new ImageFrame(n,x,y);
        for (int row=0; row<n; row++)
            Buffer.BlockCopy(bytes,offset+Header+row*n*4,src.Pixels,(n-1-row)*n*4,n*4);
        if ((src.Pixels[y*n+x] >> 24)==0) throw new InvalidDataException("Empty hotspot");
        return src;
    }

    // Fit the actual ink outlines to the badge. Rasterize at 6x resolution,
    // then area-average to preserve the thin kana strokes at small sizes.
    static double[] LetterMask(int mode, int w, int h) {
        const int aa=6;
        using (var font = new FontFamily("Yu Gothic UI"))
        using (var path = new GraphicsPath())
        using (var image = new Bitmap(w*aa,h*aa))
        using (var g = Graphics.FromImage(image)) {
            path.AddString(Letters[mode],font,(int)FontStyle.Bold,100f,PointF.Empty,StringFormat.GenericTypographic);
            var box = path.GetBounds();
            float scale = ((mode==0 ? 0.61f : 0.68f)*h*aa)/Math.Max(box.Width,box.Height);
            using (var transform = new Matrix(scale,0,0,scale,
                (w*aa-box.Width*scale)/2-box.Left*scale,
                (h*aa-box.Height*scale)/2-box.Top*scale)) {
                path.Transform(transform);
            }
            g.Clear(Color.Black);
            g.SmoothingMode=SmoothingMode.AntiAlias;
            g.PixelOffsetMode=PixelOffsetMode.Half;
            g.FillPath(Brushes.White,path);
            var mask=new double[w*h];
            for (int y=0;y<h*aa;y++) for (int x=0;x<w*aa;x++)
                mask[(y/aa)*w+x/aa] += image.GetPixel(x,y).R/(255.0*aa*aa);
            return mask;
        }
    }

    static double Clamp(double v) { return Math.Min(Math.Max(0,v),1); }
    static int Blend(int baseColor, int accent, double strength) {
        return (int)Math.Round(baseColor + (accent-baseColor)*strength);
    }
    sealed class BadgeImage {
        public int Width, Height;
        public int[] Pixels;
    }
    static BadgeImage Badge(int n, int mode) {
        // 32, 40 and 48 px frames have nearly identical visible bounds.
        double factor=Math.Max(48,n)/48.0;
        int w=(int)Math.Round(22*factor), h=(int)Math.Round(21*factor);
        var mask=LetterMask(mode,w,h);
        var result=new BadgeImage { Width=w, Height=h, Pixels=new int[w*h] };
        double radius=5.5*factor;
        var c=Accent[mode];
        for (int y=0;y<h;y++) for (int x=0;x<w;x++) {
            double dx=Math.Max(0,radius-Math.Min(x,w-1-x)-0.5);
            double dy=Math.Max(0,radius-Math.Min(y,h-1-y)-0.5);
            double edge=radius-Math.Sqrt(dx*dx+dy*dy);
            int alpha=(int)Math.Round(249*Clamp(edge+0.5));
            if (alpha==0) continue;
            double strength=Math.Max(mask[y*w+x],0.55*Clamp(factor+0.5-edge));
            result.Pixels[y*w+x]=Color.FromArgb(alpha,
                Blend(16,c.R,strength),Blend(19,c.G,strength),Blend(19,c.B,strength)).ToArgb();
        }
        return result;
    }

    static ImageFrame Combine(ImageFrame src, BadgeImage badge) {
        int n=src.Size, w=badge.Width, h=badge.Height;
        var dst = new ImageFrame(2*n,src.HotX,src.HotY);
        var b=src.Bounds();
        // Anchor at the visible bottom-right, independent of canvas padding.
        int left=b.Right+Gap, top=b.Bottom-Overlap;
        if (top<0 || left+w>dst.Size || top+h>dst.Size) throw new InvalidDataException("Badge clipped");
        for (int y=0;y<n;y++) Array.Copy(src.Pixels,y*n,dst.Pixels,y*dst.Size,n);
        for (int y=0;y<h;y++) Array.Copy(badge.Pixels,y*w,dst.Pixels,(top+y)*dst.Size+left,w);
        return dst;
    }

    static void CheckPlacement(ImageFrame src, ImageFrame dst) {
        if (src.HotX!=dst.HotX || src.HotY!=dst.HotY || dst.Size!=2*src.Size)
            throw new InvalidDataException("Cursor size or hotspot changed");
        Rectangle b=src.Bounds();
        int left=dst.Size, top=dst.Size;
        for (int y=0;y<dst.Size;y++) for (int x=0;x<dst.Size;x++) {
            int pixel=dst.Pixels[y*dst.Size+x];
            if (x<b.Right) {
                int original=y<src.Size ? src.Pixels[y*src.Size+x] : 0;
                if (pixel!=original) throw new InvalidDataException("Base cursor moved");
            } else if ((pixel>>24)!=0) {
                left=Math.Min(left,x); top=Math.Min(top,y);
            }
        }
        if (left-b.Right!=2 || b.Bottom-top!=4)
            throw new InvalidDataException("Badge is not at the bottom-right");
    }

    static void WriteCursor(string path, ImageFrame[] frames) {
        using (var output=new BinaryWriter(File.Create(path))) {
            output.Write(0x20000); output.Write((ushort)frames.Length);
            int offset=6+16*frames.Length;
            foreach (var frame in frames) {
                int size=frame.Size, length=FrameLength(size);
                // A zero width or height in the directory means 256 pixels.
                output.Write((byte)(size%256)); output.Write((byte)(size%256)); output.Write((ushort)0);
                output.Write((ushort)frame.HotX); output.Write((ushort)frame.HotY);
                output.Write(length); output.Write(offset); offset+=length;
            }
            foreach (var frame in frames) {
                int size=frame.Size, stride=MaskStride(size);
                output.Write(Header); output.Write(size); output.Write(2*size); output.Write(0x200001);
                output.Write(0); output.Write(4*size*size);
                for (int k=0;k<4;k++) output.Write(0);
                byte[] andMask = new byte[stride*size];
                for (int row=0;row<size;row++) for (int x=0;x<size;x++) {
                    int argb=frame.Pixels[(size-1-row)*size+x];
                    output.Write(argb);
                    if ((argb>>24)==0) andMask[stride*row+x/8] |= (byte)(128>>(x%8));
                }
                output.Write(andMask);
            }
            if (output.BaseStream.Length!=offset) throw new InvalidDataException("CUR size mismatch");
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    struct IconInfo { public int IsIcon, X, Y; public IntPtr Mask, Color; }
    [StructLayout(LayoutKind.Sequential)]
    struct BitmapInfo {
        public int Type, Width, Height, WidthBytes;
        public ushort Planes, BitsPerPixel;
        public IntPtr Bits;
    }
    [DllImport("user32.dll", CharSet=CharSet.Unicode, SetLastError=true)]
    static extern IntPtr LoadImageW(IntPtr instance,string name,int type,int width,int height,uint flags);
    [DllImport("user32.dll")] static extern bool GetIconInfo(IntPtr handle,out IconInfo info);
    [DllImport("user32.dll")] static extern bool DestroyCursor(IntPtr cursor);
    [DllImport("gdi32.dll")] static extern bool DeleteObject(IntPtr bitmap);
    [DllImport("gdi32.dll")] static extern int GetObjectW(IntPtr bitmap,int size,out BitmapInfo info);

    // Verify private handles only. Never select them or update a system slot.
    static void Verify(string path, ImageFrame[] frames) {
        var actual=File.ReadAllBytes(path);
        for (int i=0;i<frames.Length;i++) {
            var frame=frames[i];
            var written=ReadFrame(actual,i,2);
            for (int p=0;p<frame.Pixels.Length;p++)
                if (frame.Pixels[p]!=written.Pixels[p])
                    throw new InvalidDataException("Pixel mismatch in "+path+" "+frame.Size);
            IntPtr h=LoadImageW(IntPtr.Zero,path,2,frame.Size,frame.Size,0x10);
            if (h==IntPtr.Zero) throw new System.ComponentModel.Win32Exception(Marshal.GetLastWin32Error());
            IconInfo info=new IconInfo();
            try {
                BitmapInfo bitmap;
                if (!GetIconInfo(h,out info) || info.IsIcon!=0 || info.X!=frame.HotX || info.Y!=frame.HotY
                    || GetObjectW(info.Color,Marshal.SizeOf(typeof(BitmapInfo)),out bitmap)==0
                    || bitmap.Width!=frame.Size || bitmap.Height!=frame.Size || bitmap.BitsPerPixel!=32)
                    throw new InvalidDataException("LoadImageW mismatch: "+path+" "+frame.Size);
            } finally {
                if (info.Color!=IntPtr.Zero) DeleteObject(info.Color);
                if (info.Mask!=IntPtr.Zero) DeleteObject(info.Mask);
                DestroyCursor(h);
            }
        }
    }

    static void Preview(string path,ImageFrame[,] frames) {
        using (var sheet=new Bitmap(1180,794))
        using (var g=Graphics.FromImage(sheet))
        using (var label=new Font("Segoe UI",15,FontStyle.Regular,GraphicsUnit.Pixel))
        using (var header=new Font("Segoe UI",18,FontStyle.Bold,GraphicsUnit.Pixel))
        using (var band=new SolidBrush(Color.FromArgb(25,29,29)))
        using (var paper=new SolidBrush(Color.FromArgb(228,230,228)))
        using (var muted=new SolidBrush(Color.FromArgb(170,185,188))) {
            g.Clear(Color.FromArgb(16,19,19));
            g.InterpolationMode=InterpolationMode.NearestNeighbor;
            g.PixelOffsetMode=PixelOffsetMode.Half;
            g.DrawString("Quixotic   /   IME",header,Brushes.White,22,18);
            g.DrawString("48 px     /     1x    /    1x    /    3x",label,muted,935,21);
            for (int m=0;m<Modes.Length;m++) {
                int x=112+m*352;
                g.DrawString(Modes[m],label,muted,x,62);
                for (int s=0;s<Shapes.Length;s++) {
                    int y=90+s*172;
                    if (m==0) g.DrawString(Shapes[s],label,Brushes.White,23,y+72);
                    g.FillRectangle(band,x,y,340,164);
                    g.FillRectangle(paper,x+76,y,76,164);
                    var frame=frames[s,m];
                    var b=frame.Bounds();
                    using (var img=frame.Bitmap()) {
                        for (int i=0; i<3; i++) {
                            int k=i==2?3:1;
                            int cx=x+(i==0?38:i==1?114:246);
                            g.DrawImage(img,new Rectangle(cx-b.Width*k/2,y+82-b.Height*k/2,
                                b.Width*k,b.Height*k),b,GraphicsUnit.Pixel);
                        }
                    }
                }
            }
            sheet.Save(path,ImageFormat.Png);
        }
    }

    public static void Main(string[] args) {
        string root=Path.GetFullPath(args.Length>0?args[0]:".");
        bool previewOnly=args.Length>2 && args[1]=="--preview";
        string assets=Path.Combine(root,"assets"), dest=Path.Combine(assets,"ime");
        Directory.CreateDirectory(dest);
        var preview=new ImageFrame[Shapes.Length,Modes.Length];
        var badges=new BadgeImage[Sizes.Length,Modes.Length];
        for (int s=0;s<Shapes.Length;s++) {
            byte[] source=File.ReadAllBytes(Path.Combine(assets,Shapes[s]+".cur"));
            for (int m=0;m<Modes.Length;m++) {
                var frames=new ImageFrame[Sizes.Length];
                for (int i=0;i<Sizes.Length;i++) {
                    if (badges[i,m]==null) badges[i,m]=Badge(Sizes[i],m);
                    ImageFrame original=ReadFrame(source,i,1);
                    frames[i]=Combine(original,badges[i,m]);
                    CheckPlacement(original,frames[i]);
                }
                string path=Path.Combine(dest,Shapes[s]+"-"+Modes[m]+".cur");
                if (previewOnly) {
                    Verify(path,frames);
                } else {
                    // An application can load a cursor while this tool runs.
                    // Publish only a fully written, validated file.
                    string temp=path+"."+Guid.NewGuid().ToString("N")+".cur";
                    try {
                        WriteCursor(temp,frames);
                        Verify(temp,frames);
                        if (File.Exists(path)) File.Replace(temp,path,null);
                        else File.Move(temp,path);
                    } finally {
                        if (File.Exists(temp)) File.Delete(temp);
                    }
                }
                preview[s,m]=ReadFrame(File.ReadAllBytes(path),Array.IndexOf(Sizes,48),2);
                Console.WriteLine("Verified 10 frames: "+Path.GetFileName(path));
            }
        }
        if (previewOnly) Preview(Path.GetFullPath(args[2]),preview);
    }
}
