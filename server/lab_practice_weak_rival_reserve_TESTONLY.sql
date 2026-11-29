-- TEST-ONLY. Not balance, not product, not a normal victory.
-- Purpose: after a controlled win depleted the private rival (dead units are never resurrected),
-- give practice_demo_bot a NEW reserve of 3 weak equipped units so a second legal encounter can open.
BEGIN;
DO $$
DECLARE n INTEGER; u INTEGER; c TEXT; shape TEXT; ability TEXT;
BEGIN
 FOR n IN 1..3 LOOP
  shape:=(ARRAY['triangle','square','circle'])[n];
  ability:=(ARRAY['FiloEstocada','PlacaFortaleza','OrbeSingularidad'])[n];
  INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES(shape,1,10,20,30)RETURNING id INTO u;
  INSERT INTO lab_owned_units(entity_id,player_id)VALUES(u,'practice_demo_bot');
  c:='practice_demo_bot_reserve_chip_'||n;
  INSERT INTO lab_class_chips(id,player_id,class)VALUES(c,'practice_demo_bot',shape);
  INSERT INTO lab_chip_assignments(chip_id,entity_id,ability)VALUES(c,u,ability);
 END LOOP;
END $$;
COMMIT;
