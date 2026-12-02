request?.fetch<Result>(`first
second`)!.then(response => { use(response); done(); });

(request?.fetch<Result>(`first
second`)).then(response => { use(response); done(); });

expect(someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThr))?.format(String.raw`
  ${result}
`);
