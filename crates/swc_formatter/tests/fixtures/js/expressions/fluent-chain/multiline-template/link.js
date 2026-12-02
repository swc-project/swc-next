request.fetch(`first
second`).then(response => { use(response); done(); });

Client.fetch(String.raw`first\n
  ${name} second`).then(onComplete).catch(onError);

request.fetch(`first
second`, options).then(onComplete).catch(onError);

request.fetch(`single line`).then(onComplete);
