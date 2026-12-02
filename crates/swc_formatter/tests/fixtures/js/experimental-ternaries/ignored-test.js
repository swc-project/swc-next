const result = cached ? cached : read(  key  ) /* prettier-ignore */ ? hit : miss;
