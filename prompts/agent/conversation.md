# How the agent run went

The agent was started next to a running thermopro-monitor that heard five
sensors and one air conditioner, with `floor-plan.png` and no config file.

It read `/api/discover`, `/api/config` and `/api/ac`, then stopped and asked:

> I found 5 sensors in range:
>
> | ID | Temperature | Humidity | Battery |
> |---|---|---|---|
> | B7E1 | 22.9 °C | 44% | 100% |
> | A1B2 | 23.2 °C | 39% | 100% |
> | 9C0D | 21.7 °C | 46% | 100% |
> | E5F6 | 3.3 °C | 77% | 100% |
> | C3D4 | 20.6 °C | 47% | 1% |
>
> E5F6 reads 3.3 °C, and your air conditioner reports 4 °C outdoors, so
> E5F6 is probably on the loggia. C3D4's battery is at 1%.
>
> 1. Which room is each sensor in? Is E5F6 on the loggia?
> 2. Which room is the "Living room" air conditioner in, and on which wall?
> 3. Do you want a title other than "Home", or different names?

The answer:

> A1B2 living room, C3D4 bedroom, 9C0D kitchen, B7E1 kids' room, E5F6
> loggia. Default spots are fine. The air conditioner is in the living
> room, in the middle of the wall opposite the window. Title "My flat".

It then drew the rooms at 1 px = 1 cm from the picture, wrote
`result.json`, ran the check command (the service started and loaded 5
sensors), stopped it, and said that the service needs a restart.
