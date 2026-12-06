using System;
using System.IO;
using System.IO.Pipes;
using System.Security.AccessControl;
using System.Security.Principal;
using System.Text;
using System.Threading;
using System.Threading.Tasks;
using System.Web.Script.Serialization;
using System.Windows.Threading;

namespace Maccy.Windows;

internal sealed class Commands : IDisposable
{
    private readonly CancellationTokenSource stop = new();
    private readonly Dispatcher dispatcher;
    private readonly Controller controller;
    private readonly PipeSecurity security = new();
    private readonly Task listener;

    internal Commands(Dispatcher dispatcher, Controller controller)
    {
        this.dispatcher = dispatcher;
        this.controller = controller;
        security.SetAccessRuleProtection(true, false);
        security.AddAccessRule(new PipeAccessRule(new SecurityIdentifier(WellKnownSidType.NetworkSid, null),
            PipeAccessRights.FullControl, AccessControlType.Deny));
        security.AddAccessRule(new PipeAccessRule(WindowsIdentity.GetCurrent().User,
            PipeAccessRights.FullControl, AccessControlType.Allow));
        listener = Listen();
    }
    private async Task Listen()
    {
        while (!stop.IsCancellationRequested)
        {
            var pipe = new NamedPipeServerStream(Instance.Pipe, PipeDirection.InOut, -1,
                PipeTransmissionMode.Byte, PipeOptions.Asynchronous, 4096, 4096, security);
            try { await pipe.WaitForConnectionAsync(stop.Token).ConfigureAwait(false); }
            catch (OperationCanceledException) { pipe.Dispose(); return; }
            _ = Serve(pipe);
        }
    }
    private async Task Serve(NamedPipeServerStream pipe)
    {
        using (pipe)
        using (var timeout = CancellationTokenSource.CreateLinkedTokenSource(stop.Token))
        {
            timeout.CancelAfter(TimeSpan.FromSeconds(30));
            try
            {
                var bytes = new byte[128];
                int length = 0;
                while (length < bytes.Length)
                {
                    if (await pipe.ReadAsync(bytes, length, 1, timeout.Token).ConfigureAwait(false) == 0) return;
                    if (bytes[length++] == 10) break;
                }
                var command = Encoding.UTF8.GetString(bytes, 0, length).TrimEnd('\r','\n');
                string result;
                try
                {
                    var value = await dispatcher.InvokeAsync(() => controller.Command(command)).Task.Unwrap().ConfigureAwait(false);
                    result = "OK\n" + new JavaScriptSerializer { MaxJsonLength = int.MaxValue }.Serialize(value);
                }
                catch (Exception ex) { result = "ERROR\n" + ex.Message; }
                byte[] response = Encoding.UTF8.GetBytes(result);
                await pipe.WriteAsync(response, 0, response.Length, timeout.Token).ConfigureAwait(false);
            }
            catch (Exception ex) when (ex is IOException || ex is OperationCanceledException || ex is ObjectDisposedException) { }
        }
    }
    public void Dispose() => stop.Cancel();
}
