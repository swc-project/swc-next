const result = <Response>(/* leading */ getClient(veryLongDependencyName, anotherDependencyName).query(`first
second`));

function read() {
  return (/* leading */ getClient().query(`first
second`).save(`another
message`));
}
