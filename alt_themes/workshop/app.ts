import { Component, inject, computed } from '@angular/core';
import { FormsModule } from '@angular/forms';
import { House } from '../shared/state';
import { DemoBar, Actions, Activity, Card } from '../shared/kit';
@Component({selector:'app-root',imports:[FormsModule,DemoBar,Actions,Activity,Card],templateUrl:'./app.html'})
export class App {s=inject(House);filter='all';query='';view='board';
 available(){return this.s.listings().filter(l=>(this.filter==='all'||l.side===this.filter)&&(`${l.title} ${l.seller_name}`.toLowerCase().includes(this.query.toLowerCase())));}
 pending=computed(()=>this.s.offers().filter(o=>o.status==='OPEN'));
 done=computed(()=>this.s.offers().filter(o=>o.status==='ACCEPTED'));
}
