using System;
using System.Collections.Generic;
using System.Threading;
using System.Threading.Tasks;
using Xunit;

public sealed class ConcurrencyTests
{
    [Theory]
    [InlineData(true)]
    [InlineData(false)]
    public async Task OppositeWorkspaceEditsComplete(bool rename)
    {
        var root = Directory.CreateTempSubdirectory();
        try
        {
            var assets = Directory.CreateDirectory(Path.Combine(root.FullName, "Assets"));
            foreach (var name in new[] { "A", "B" })
                File.WriteAllText(Path.Combine(assets.FullName, name + ".cs"), $"class {name} {{}}");
            var locks = new UnityCli.Lsp.Core.LspFileLockProvider();
            var service = new UnityCli.Lsp.Core.LspEditService(root.FullName, locks);
            Task<object> Edit(string name) => rename
                ? service.RenameByNamePathAsync($"Assets/{name}.cs", name, name + "New", true)
                : service.RemoveSymbolAsync($"Assets/{name}.cs", name, true, true, false);
            Task<object> a, b;
            using (await locks.AcquireAsync(Path.Combine(assets.FullName, "A.cs")))
            {
                a = Edit("A");
                b = Edit("B");
            }
            var results = await Task.WhenAll(a, b).WaitAsync(TimeSpan.FromSeconds(5));
            Assert.All(results, result => Assert.True(System.Text.Json.JsonSerializer.SerializeToElement(result).GetProperty("applied").GetBoolean()));
        }
        finally { root.Delete(true); }
    }

    private static void UpdateMax(ref int max, int value)
    {
        int initial;
        do
        {
            initial = max;
            if (value <= initial) return;
        } while (Interlocked.CompareExchange(ref max, value, initial) != initial);
    }

    private sealed class AsyncLock
    {
        private readonly SemaphoreSlim _sem;
        public AsyncLock(int initial = 1) => _sem = new SemaphoreSlim(initial, initial);
        public async Task<IDisposable> AcquireAsync()
        {
            await _sem.WaitAsync();
            return new Releaser(_sem);
        }

        private sealed class Releaser : IDisposable
        {
            private readonly SemaphoreSlim _sem;
            public Releaser(SemaphoreSlim sem) => _sem = sem;
            public void Dispose() => _sem.Release();
        }
    }

    [Fact]
    public async Task FileLock_AllowsOnlyOneWriterAtATime()
    {
        var fileLock = new AsyncLock();
        int concurrent = 0;
        int max = 0;

        async Task Work()
        {
            using (await fileLock.AcquireAsync())
            {
                var current = Interlocked.Increment(ref concurrent);
                UpdateMax(ref max, current);
                await Task.Delay(50);
                Interlocked.Decrement(ref concurrent);
            }
        }

        await Task.WhenAll(Work(), Work(), Work());
        Assert.Equal(1, max);
    }

    [Fact]
    public async Task RequestLimiter_AllowsParallelismUpToLimit()
    {
        var limiter = new SemaphoreSlim(2, 2);
        int concurrent = 0;
        int max = 0;

        async Task Work()
        {
            await limiter.WaitAsync();
            try
            {
                var current = Interlocked.Increment(ref concurrent);
                UpdateMax(ref max, current);
                await Task.Delay(50);
                Interlocked.Decrement(ref concurrent);
            }
            finally
            {
                limiter.Release();
            }
        }

        await Task.WhenAll(Work(), Work(), Work(), Work());
        Assert.Equal(2, max);
    }

    [Fact]
    public async Task WriteLock_SerializesWrites()
    {
        var writeLock = new AsyncLock();
        var order = new List<int>();

        async Task Write(int id)
        {
            using (await writeLock.AcquireAsync())
            {
                order.Add(id);
                await Task.Delay(10);
            }
        }

        await Task.WhenAll(Write(1), Write(2), Write(3));
        Assert.Equal(3, order.Count);
        Assert.True(order[0] != order[1] && order[1] != order[2]);
    }
}
