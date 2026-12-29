Program 6 selects the same `<<` entity in both `spec=Stream::PrintValue<R, void>` rows at `print.h:2:166`, namely `Out<char>::operator<<@print.h:2:67`.
Program 3 changes both that row and `o << r` from the free template at `b.h:2:180` to the member at `print.h:2:67`. Only the source has a selected `spec=operator<<` row for `probe@b.h:2:6`.
The image finds `acme::probe<acme::R>@b.h:2:76` only under failed, discarded-only `key=deduce:operator<<…#default2/e0`. There is no image `probe` under the selected member. All four Kiln `10fb7ab215fa` dumps are complete.
