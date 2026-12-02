const query: string = `select * from some_table where some_column = 1 and other_column = 2 and x`;
const taggedQuery: string = sql`select * from some_table where some_column = 1 and other_column = 2`;
const definition: Type = class extends DefaultDefinitionForTheLongRunningMigrationService {};
const resultValue: string | number | undefined | null | boolean | symbol | Foo = true;
const annotationWithAnOrdinaryUnion: string | number = `select * from some_table where some_column = 1 and other_column = 2`;
