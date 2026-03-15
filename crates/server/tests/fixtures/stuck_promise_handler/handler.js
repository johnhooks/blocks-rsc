// Handler that awaits a promise which never resolves. Should be terminated by timeout.
await new Promise(() => {});
