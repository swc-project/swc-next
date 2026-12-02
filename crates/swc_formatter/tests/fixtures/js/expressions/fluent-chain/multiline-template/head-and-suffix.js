connect(`first
second`).then(response => { use(response); done(); });

new Client(`first
second`).fetch().then(response => { use(response); done(); });

request.fetch(`first
second`).then(onComplete).value;

expect(someFunction(argumentNumberOne, argumentNumberTwo, argumentNumberThr)).format(String.raw`
  ${result}
`).value;
