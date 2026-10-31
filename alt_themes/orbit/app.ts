import { Component, inject } from '@angular/core';
import { House } from '../shared/state';
import { DemoBar, Actions, Card } from '../shared/kit';
@Component({selector:'app-root',imports:[DemoBar,Actions,Card],templateUrl:'./app.html'})
export class App {s=inject(House);person='mom';
 selected(){return this.s.people().find(p=>p.username===this.person) ?? this.s.people()[0];}
 listings(){return this.s.listings().filter(l=>l.seller===this.selected().account);}
 exchanges(){return this.s.history().filter(t=>t.postings.some(p=>p.account===this.selected().account)).slice(0,6);}
}

