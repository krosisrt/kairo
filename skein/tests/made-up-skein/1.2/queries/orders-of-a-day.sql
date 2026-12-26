--: name="Orders of a day" word=od bar engine=postgres hosts=orders
select id, total from orders where day = {{ask:Day}};
