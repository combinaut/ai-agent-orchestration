SELECT id,mode,at,alert,inode,end FROM (
  SELECT o.id,o.mode,o.at,o.alert,o.inode,o.end,o.due
  FROM outbox o LEFT JOIN routes r ON o.id=r.id
  WHERE o.due<=?1 AND coalesce(r.owner_done,0)=0
  UNION ALL
  SELECT -o.id,o.mode,o.at,o.alert,o.inode,o.end,r.fallback_due
  FROM outbox o JOIN routes r ON o.id=r.id
  WHERE r.fallback_due<=?1
) ORDER BY due,id LIMIT 200
