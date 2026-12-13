using System.Runtime.InteropServices;

namespace Compuse.Observer;

internal static class DpapiCrypto
{
    private const uint CryptProtectUiForbidden = 0x1;

    internal static byte[] Protect(byte[] plaintext)
    {
        nint inputPtr = Marshal.AllocHGlobal(plaintext.Length);
        try
        {
            Marshal.Copy(plaintext, 0, inputPtr, plaintext.Length);
            DataBlob input = new() { Size = plaintext.Length, Data = inputPtr };
            DataBlob output = default;

            if (!CryptProtectData(ref input, null, nint.Zero, nint.Zero, nint.Zero, CryptProtectUiForbidden, out output))
            {
                throw new InvalidOperationException($"DPAPI CryptProtectData failed with Win32 error {Marshal.GetLastWin32Error()}.");
            }

            try
            {
                byte[] encrypted = new byte[output.Size];
                Marshal.Copy(output.Data, encrypted, 0, output.Size);
                return encrypted;
            }
            finally
            {
                if (output.Data != nint.Zero)
                {
                    _ = LocalFree(output.Data);
                }
            }
        }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
    }

    internal static byte[] Unprotect(byte[] ciphertext)
    {
        nint inputPtr = Marshal.AllocHGlobal(ciphertext.Length);
        try
        {
            Marshal.Copy(ciphertext, 0, inputPtr, ciphertext.Length);
            DataBlob input = new() { Size = ciphertext.Length, Data = inputPtr };
            DataBlob output = default;

            if (!CryptUnprotectData(ref input, nint.Zero, nint.Zero, nint.Zero, nint.Zero, CryptProtectUiForbidden, out output))
            {
                throw new InvalidOperationException($"DPAPI CryptUnprotectData failed with Win32 error {Marshal.GetLastWin32Error()}.");
            }

            try
            {
                byte[] decrypted = new byte[output.Size];
                Marshal.Copy(output.Data, decrypted, 0, output.Size);
                return decrypted;
            }
            finally
            {
                if (output.Data != nint.Zero)
                {
                    _ = LocalFree(output.Data);
                }
            }
        }
        finally
        {
            Marshal.FreeHGlobal(inputPtr);
        }
    }

    [StructLayout(LayoutKind.Sequential)]
    private struct DataBlob
    {
        public int Size;
        public nint Data;
    }

    [DllImport("crypt32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptProtectData(
        ref DataBlob pDataIn,
        string? szDataDescr,
        nint pOptionalEntropy,
        nint pvReserved,
        nint pPromptStruct,
        uint dwFlags,
        out DataBlob pDataOut);

    [DllImport("crypt32.dll", CharSet = CharSet.Unicode, SetLastError = true)]
    [return: MarshalAs(UnmanagedType.Bool)]
    private static extern bool CryptUnprotectData(
        ref DataBlob pDataIn,
        nint ppszDataDescr,
        nint pOptionalEntropy,
        nint pvReserved,
        nint pPromptStruct,
        uint dwFlags,
        out DataBlob pDataOut);

    [DllImport("kernel32.dll", SetLastError = true)]
    private static extern nint LocalFree(nint hMem);
}
